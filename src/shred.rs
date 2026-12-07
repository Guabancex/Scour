//! Privacy tools: shredding files, finding scattered junk (deep scan), and decoy files (chaff).

use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Small fast random numbers (not for cryptography; only to overwrite and to make decoys).
struct Rng(u64);
impl Rng {
    fn new() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Rng(t ^ (std::process::id() as u64) << 32 | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn fill(&mut self, buf: &mut [u8]) {
        for c in buf.chunks_mut(8) {
            let v = self.next().to_le_bytes();
            c.copy_from_slice(&v[..c.len()]);
        }
    }
}

/// Overwrite a file with random data, flush it to disk, rename it, then delete it.
/// On SSDs the drive may keep old copies of the data elsewhere; Drive Wiper's TRIM helps there.
fn shred_file(p: &Path, rng: &mut Rng) -> std::io::Result<u64> {
    let len = std::fs::metadata(p)?.len();
    {
        let mut f = std::fs::OpenOptions::new().write(true).open(p)?;
        f.seek(SeekFrom::Start(0))?;
        let mut buf = vec![0u8; 1 << 20];
        let mut left = len;
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            rng.fill(&mut buf[..n]);
            f.write_all(&buf[..n])?;
            left -= n as u64;
        }
        f.sync_all()?;
        f.set_len(0)?;
    }
    // A random name hides the original file name in the folder's records.
    let tmp = p.with_file_name(format!("{:016x}.tmp", rng.next()));
    let target = if std::fs::rename(p, &tmp).is_ok() {
        tmp
    } else {
        p.to_path_buf()
    };
    std::fs::remove_file(target)?;
    Ok(len)
}

/// Shred a file, or every file in a folder (then the empty folders). Returns (files, bytes, failed).
/// Links and junctions are never followed.
pub fn shred(p: &Path) -> (u64, u64, u64) {
    let mut rng = Rng::new();
    let (mut n, mut b, mut bad) = (0, 0, 0);
    let Ok(m) = std::fs::symlink_metadata(p) else {
        return (0, 0, 1);
    };
    if m.file_type().is_symlink() {
        return (0, 0, 1);
    }
    if m.is_file() {
        return match shred_file(p, &mut rng) {
            Ok(len) => (1, len, 0),
            Err(_) => (0, 0, 1),
        };
    }
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        let (a, c, d) = shred(&e.path());
        n += a;
        b += c;
        bad += d;
    }
    let _ = std::fs::remove_dir(p);
    (n, b, bad)
}

/// Names of scattered junk files found by Deep Scan.
pub fn is_scattered_junk(name: &str) -> bool {
    let n = name.to_lowercase();
    n == "thumbs.db"
        || n == "ehthumbs.db"
        || n == ".ds_store"
        || n.starts_with("._")
        || n.starts_with("~$")
        || [".bak", ".tmp", ".old", ".dmp", ".chk", ".gid"]
            .iter()
            .any(|e| n.ends_with(e))
}

/// Search a folder or drive for scattered junk (Thumbs.db, .DS_Store, *.bak, *.tmp, Office ~$ files…).
pub fn deep_scan(root: &Path, stop: &AtomicBool, seen: &AtomicU64) -> Vec<(PathBuf, u64)> {
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    let windir = crate::sys::env_path("WINDIR")
        .to_string_lossy()
        .to_lowercase();
    while let Some(d) = stack.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        // Windows' own folder is never searched.
        if !windir.is_empty() && d.to_string_lossy().to_lowercase().starts_with(&windir) {
            continue;
        }
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(m) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            if m.file_type().is_symlink() {
                continue;
            }
            if m.is_dir() {
                stack.push(e.path());
            } else {
                seen.fetch_add(1, Ordering::Relaxed);
                if is_scattered_junk(&e.file_name().to_string_lossy()) {
                    out.push((e.path(), m.len()));
                }
            }
        }
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.1));
    out
}

const WORDS: &[&str] = &[
    "meeting", "notes", "project", "draft", "budget", "plan", "review", "travel", "recipe",
    "garden", "invoice", "summary", "monday", "report", "photos", "list", "ideas", "schedule",
    "update", "family", "school", "weekend", "music", "account", "the", "and", "with", "for",
    "about", "next", "from", "before", "after", "today", "should", "check", "call", "send",
];

/// Create decoy text files (chaff) that look like ordinary notes, to blur real activity.
pub fn chaff(dir: &Path, count: usize) -> std::io::Result<usize> {
    std::fs::create_dir_all(dir)?;
    let mut rng = Rng::new();
    let pick = |r: &mut Rng| WORDS[(r.next() % WORDS.len() as u64) as usize];
    for i in 0..count {
        let title = format!("{} {} {}", pick(&mut rng), pick(&mut rng), i + 1);
        let words: Vec<&str> = (0..200 + rng.next() % 1800)
            .map(|_| pick(&mut rng))
            .collect();
        let body: String = words.chunks(12).map(|c| c.join(" ") + ".\n").collect();
        std::fs::write(dir.join(format!("{title}.txt")), body)?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shreds_files_and_folders_but_not_through_links() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("secret");
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a.txt"), b"password123").unwrap();
        std::fs::write(d.join("sub/b.txt"), [7u8; 3000]).unwrap();
        let keep = t.path().join("keep");
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::write(keep.join("k.txt"), b"keep").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&keep, d.join("link")).unwrap();
        let (n, b, _) = shred(&d);
        assert_eq!((n, b), (2, 3011));
        assert!(!d.join("a.txt").exists() && keep.join("k.txt").exists());
    }

    #[test]
    fn recognises_scattered_junk() {
        assert!(
            is_scattered_junk("Thumbs.db")
                && is_scattered_junk("~$report.docx")
                && is_scattered_junk("x.BAK")
        );
        assert!(!is_scattered_junk("desktop.ini") && !is_scattered_junk("photo.jpg"));
    }
}
