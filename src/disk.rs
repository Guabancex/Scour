//! Disk Analyzer and Duplicate Finder.

use std::collections::HashMap;
use std::hash::Hasher;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub const CATEGORIES: [(&str, &[&str]); 6] = [
    (
        "Pictures",
        &[
            "jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "tif", "tiff", "raw", "cr2", "nef",
            "svg", "psd",
        ],
    ),
    (
        "Music",
        &["mp3", "flac", "wav", "aac", "m4a", "ogg", "wma", "opus"],
    ),
    (
        "Videos",
        &[
            "mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "flv", "ts",
        ],
    ),
    (
        "Documents",
        &[
            "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "rtf", "odt", "md", "csv",
            "epub",
        ],
    ),
    (
        "Archives",
        &["zip", "rar", "7z", "tar", "gz", "iso", "cab", "msi"],
    ),
    ("Programs", &["exe", "dll", "sys"]),
];

#[derive(Default, Clone)]
pub struct Analysis {
    pub root: PathBuf,
    /// (bytes, files) per CATEGORIES entry, then "Other" last.
    pub cats: Vec<(u64, u64)>,
    pub largest: Vec<(PathBuf, u64)>,
    /// Sizes of folders (and files of 1 MB or more) up to TREE_DEPTH levels below the root, for the treemap.
    pub sizes: HashMap<PathBuf, u64>,
    /// Folder -> its entries in `sizes`, biggest first (built once, so drawing the map stays cheap).
    index: HashMap<PathBuf, Vec<(PathBuf, u64)>>,
}

const TREE_DEPTH: usize = 5;

impl Analysis {
    /// Biggest entries directly inside `dir`, plus everything smaller as one "other files" entry.
    pub fn children(&self, dir: &Path) -> Vec<(PathBuf, u64)> {
        let mut v: Vec<(PathBuf, u64)> = self.index.get(dir).cloned().unwrap_or_default();
        let listed: u64 = v.iter().map(|x| x.1).sum();
        let total = self.sizes.get(dir).copied().unwrap_or(listed);
        v.truncate(40);
        let shown: u64 = v.iter().map(|x| x.1).sum();
        if total > shown {
            v.push((dir.join("…"), total - shown));
        }
        v
    }

    /// True if the entry is a folder with something inside to open.
    pub fn is_folder(&self, p: &Path) -> bool {
        self.index.get(p).is_some_and(|v| !v.is_empty())
    }
}

/// Squarified treemap: lay out `sizes` (biggest first) in a w×h box. Returns (x, y, w, h) per item, same order.
pub fn treemap(sizes: &[u64], w: f32, h: f32) -> Vec<(f32, f32, f32, f32)> {
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    let mut out = vec![(0.0, 0.0, 0.0, 0.0); sizes.len()];
    if total <= 0.0 || w <= 0.0 || h <= 0.0 {
        return out;
    }
    let scale = (w as f64 * h as f64) / total;
    let areas: Vec<f64> = sizes.iter().map(|&s| s as f64 * scale).collect();
    let (mut x, mut y, mut rw, mut rh) = (0.0f64, 0.0f64, w as f64, h as f64);
    let mut i = 0;
    while i < areas.len() {
        let side = rw.min(rh);
        let worst = |row: &[f64]| {
            let s: f64 = row.iter().sum();
            let (mx, mn) = row
                .iter()
                .fold((0.0f64, f64::MAX), |(a, b), &v| (a.max(v), b.min(v)));
            ((side * side * mx) / (s * s)).max((s * s) / (side * side * mn.max(1e-9)))
        };
        let mut j = i + 1;
        while j < areas.len() && worst(&areas[i..=j]) <= worst(&areas[i..j]) {
            j += 1;
        }
        let row = &areas[i..j];
        let sum: f64 = row.iter().sum();
        let thick = sum / side;
        let mut off = 0.0;
        for (k, a) in row.iter().enumerate() {
            let len = a / thick;
            out[i + k] = if rw >= rh {
                (x as f32, (y + off) as f32, thick as f32, len as f32)
            } else {
                ((x + off) as f32, y as f32, len as f32, thick as f32)
            };
            off += len;
        }
        if rw >= rh {
            x += thick;
            rw -= thick;
        } else {
            y += thick;
            rh -= thick;
        }
        i = j;
    }
    out
}

/// Files that live in the cloud (OneDrive placeholders) or are links: never opened.
#[cfg(windows)]
fn cloud_or_link(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
}
#[cfg(not(windows))]
fn cloud_or_link(_: &std::fs::Metadata) -> bool {
    false
}

fn walk(
    dir: &Path,
    stop: &AtomicBool,
    seen: &AtomicU64,
    f: &mut impl FnMut(PathBuf, &std::fs::Metadata),
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let Ok(m) = std::fs::symlink_metadata(e.path()) else {
            continue;
        };
        if m.file_type().is_symlink() {
            continue;
        }
        if m.is_dir() {
            walk(&e.path(), stop, seen, f);
        } else {
            seen.fetch_add(1, Ordering::Relaxed);
            f(e.path(), &m);
        }
    }
}

pub fn analyze(root: &Path, stop: &AtomicBool, seen: &AtomicU64) -> Analysis {
    let mut a = Analysis {
        root: root.to_path_buf(),
        cats: vec![(0, 0); CATEGORIES.len() + 1],
        largest: vec![],
        sizes: HashMap::new(),
        index: HashMap::new(),
    };
    let depth0 = root.components().count();
    walk(root, stop, seen, &mut |p, m| {
        let mut anc = p.parent();
        while let Some(d) = anc {
            let depth = d.components().count();
            if depth < depth0 {
                break;
            }
            if depth - depth0 < TREE_DEPTH {
                *a.sizes.entry(d.to_path_buf()).or_default() += m.len();
            }
            anc = d.parent();
        }
        if m.len() >= 1 << 20 && p.components().count() - depth0 <= TREE_DEPTH {
            a.sizes.insert(p.clone(), m.len());
        }
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let i = CATEGORIES
            .iter()
            .position(|(_, exts)| exts.contains(&ext.as_str()))
            .unwrap_or(CATEGORIES.len());
        a.cats[i].0 += m.len();
        a.cats[i].1 += 1;
        a.largest.push((p, m.len()));
        if a.largest.len() > 200 {
            a.largest.sort_by_key(|x| std::cmp::Reverse(x.1));
            a.largest.truncate(25);
        }
    });
    a.largest.sort_by_key(|x| std::cmp::Reverse(x.1));
    a.largest.truncate(25);
    for (p, b) in &a.sizes {
        if let Some(parent) = p.parent() {
            a.index
                .entry(parent.to_path_buf())
                .or_default()
                .push((p.clone(), *b));
        }
    }
    a.index
        .values_mut()
        .for_each(|v| v.sort_by_key(|x| std::cmp::Reverse(x.1)));
    a
}

/// Hash `len` bytes from the start and the same from the end (or the whole file).
fn hash(p: &Path, part: Option<u64>) -> Option<u64> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut feed = |f: &mut std::fs::File, limit: u64| -> Option<()> {
        let mut left = limit;
        while left > 0 {
            let cap = left.min(buf.len() as u64) as usize;
            let n = f.read(&mut buf[..cap]).ok()?;
            if n == 0 {
                break;
            }
            h.write(&buf[..n]);
            left -= n as u64;
        }
        Some(())
    };
    match part {
        Some(n) => {
            feed(&mut f, n)?;
            f.seek(SeekFrom::End(-(n.min(f.metadata().ok()?.len()) as i64)))
                .ok()?;
            feed(&mut f, n)?;
        }
        None => feed(&mut f, u64::MAX)?,
    }
    Some(h.finish())
}

/// Read until the buffer is full or the file ends (a short read isn't the end).
fn fill(f: &mut std::fs::File, buf: &mut [u8]) -> Option<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(_) => return None,
        }
    }
    Some(n)
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    let (Ok(mut x), Ok(mut y)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let (mut p, mut q) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let (Some(n), Some(m)) = (fill(&mut x, &mut p), fill(&mut y, &mut q)) else {
            return false;
        };
        if n != m || p[..n] != q[..m] {
            return false;
        }
        if n == 0 {
            return true;
        }
    }
}

/// Groups of files (>= 1 MB) with identical content, biggest first.
// shortcut: hard links to one file show up as duplicates (removing one frees nothing); compare file IDs if users report it.
pub fn duplicates(root: &Path, stop: &AtomicBool, seen: &AtomicU64) -> Vec<Vec<(PathBuf, u64)>> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    walk(root, stop, seen, &mut |p, m| {
        if m.len() >= 1 << 20 && !cloud_or_link(m) {
            by_size.entry(m.len()).or_default().push(p);
        }
    });
    let mut groups: Vec<Vec<(PathBuf, u64)>> = vec![];
    for (size, files) in by_size.into_iter().filter(|(_, v)| v.len() > 1) {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let mut quick: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        for f in files {
            if let Some(h) = hash(&f, Some(64 * 1024)) {
                quick.entry(h).or_default().push(f);
            }
        }
        for mut cand in quick.into_values().filter(|v| v.len() > 1) {
            // Split candidates into groups of byte-for-byte identical files.
            while cand.len() > 1 {
                let first = cand.remove(0);
                let (same, rest): (Vec<PathBuf>, Vec<PathBuf>) =
                    cand.into_iter().partition(|f| same_bytes(&first, f));
                if !same.is_empty() {
                    groups.push(
                        std::iter::once(first)
                            .chain(same)
                            .map(|f| (f, size))
                            .collect(),
                    );
                }
                cand = rest;
            }
        }
    }
    groups.sort_by(|a, b| (b[0].1 * b.len() as u64).cmp(&(a[0].1 * a.len() as u64)));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_true_duplicates_only() {
        let d = tempfile::tempdir().unwrap();
        let big = vec![7u8; 2 << 20];
        let mut other = big.clone();
        other[1 << 20] = 8; // same size, same start and end, different middle
        std::fs::write(d.path().join("a.bin"), &big).unwrap();
        std::fs::write(d.path().join("b.bin"), &big).unwrap();
        std::fs::write(d.path().join("c.bin"), &other).unwrap();
        let g = duplicates(d.path(), &AtomicBool::new(false), &AtomicU64::new(0));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].len(), 2);
        let a = analyze(d.path(), &AtomicBool::new(false), &AtomicU64::new(0));
        assert_eq!(a.cats.last().unwrap().1, 3);
        assert_eq!(a.sizes[d.path()], 6 << 20);
        assert_eq!(a.children(d.path()).len(), 3);
    }

    #[test]
    fn treemap_fills_the_box_without_overlap() {
        let r = treemap(&[60, 30, 10], 100.0, 50.0);
        let area: f32 = r.iter().map(|q| q.2 * q.3).sum();
        assert!((area - 5000.0).abs() < 1.0);
        assert!((r[0].2 * r[0].3 - 3000.0).abs() < 1.0);
        for q in &r {
            assert!(q.0 >= -0.01 && q.1 >= -0.01 && q.0 + q.2 <= 100.01 && q.1 + q.3 <= 50.01);
        }
    }
}
