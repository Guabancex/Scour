//! `scour.exe --elevated <task> <result-file> [args]`: the administrator side of a task.
//! Started by `sys::run_elevated` through a UAC prompt. Arguments are checked strictly:
//! only the named tasks exist, and every value must have the expected shape.

use crate::{sys, tools, updates, win_privacy};

fn letter(args: &[String]) -> Result<&str, String> {
    match args.first() {
        Some(l) if l.len() == 1 && l.as_bytes()[0].is_ascii_uppercase() => Ok(l),
        _ => Err("Invalid drive letter.".into()),
    }
}

fn list_points() -> Result<String, String> {
    sys::ps(tools::LIST_SCRIPT)
        .ok_or_else(|| "Could not read restore points. System Protection may be off.".into())
}

/// Returned when Windows made no new restore point, so the app can ask the user.
pub const NO_POINT: &str = "NO_RESTORE_POINT";

/// Make a restore point and check one was really added. Windows silently skips it when
/// System Protection is off or one was made in the last 24 hours. `force`: go on anyway.
pub fn restore_point(desc: &str, force: bool) -> Result<(), String> {
    // Compare the newest sequence number, not the count: when the space is full Windows
    // deletes the oldest point as it adds one.
    let newest = || {
        tools::parse_points(&list_points().unwrap_or_default())
            .first()
            .map_or(0, |p| p.seq)
    };
    let before = newest();
    let made = tools::create_restore_point(desc).is_ok() && newest() > before;
    if made || force {
        Ok(())
    } else {
        Err(NO_POINT.into())
    }
}

fn task(name: &str, args: &[String]) -> Result<String, String> {
    match name {
        "restore-list" => list_points(),
        "restore-create" => {
            let before = tools::parse_points(&list_points().unwrap_or_default()).len();
            tools::create_restore_point("Scour restore point")?;
            let list = list_points()?;
            let new = tools::parse_points(&list).len() > before;
            Ok(format!("{}\n{list}", if new { "NEW" } else { "SAME" }))
        }
        "restore-delete" => {
            let seq: u32 = args
                .first()
                .and_then(|s| s.parse().ok())
                .ok_or("Invalid restore point.")?;
            tools::remove_restore_point(seq)?;
            list_points()
        }
        "wipe" => {
            let l = letter(args)?;
            sys::run("cipher.exe", &[&format!("/w:{l}:\\")])
                .map(|_| String::new())
                .ok_or_else(|| "cipher could not wipe the drive.".into())
        }
        "trim" => {
            let l = letter(args)?;
            sys::run("defrag.exe", &[&format!("{l}:"), "/L"])
                .map(|_| String::new())
                .ok_or_else(|| "Windows could not TRIM the drive.".into())
        }
        "drivers" => {
            let force = args.first().is_some_and(|a| a == "force");
            let args = &args[usize::from(force)..];
            if args.is_empty()
                || !args
                    .iter()
                    .all(|a| a.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
            {
                return Err("Invalid driver list.".into());
            }
            restore_point("Scour: before driver update", force)?;
            sys::ps(&updates::install_script(args))
                .ok_or_else(|| "Windows Update could not install the drivers.".into())
        }
        "privacy" => win_privacy::apply_machine(args),
        _ => Err("Unknown task.".into()),
    }
}

/// Entry point for `--elevated`. Writes "OK\n<output>" or "ERR\n<reason>" to the result file.
pub fn main(args: &[String]) {
    let (Some(name), Some(out)) = (args.first(), args.get(1)) else {
        return;
    };
    // The result file must be a new `elevated-<n>-<n>.txt` in a folder named Scour. It may be
    // another user's folder: elevating with a different admin account is common on family PCs.
    let out = std::path::PathBuf::from(out);
    let name_ok = out.file_name().is_some_and(|n| {
        let n = n.to_string_lossy();
        n.strip_prefix("elevated-")
            .and_then(|r| r.strip_suffix(".txt"))
            .is_some_and(|r| {
                r.split('-')
                    .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
            })
    });
    let dir_ok = out
        .parent()
        .and_then(|p| p.file_name())
        .is_some_and(|d| d == "Scour");
    if !name_ok || !dir_ok || out.exists() {
        sys::log(&format!(
            "elevated task {name}: refused result path {}",
            out.display()
        ));
        return;
    }
    let text = match task(name, &args[2..]) {
        Ok(o) => format!("OK\n{o}"),
        Err(e) => format!("ERR\n{e}"),
    };
    sys::log(&format!(
        "elevated task {name}: {}",
        text.lines().next().unwrap_or_default()
    ));
    // create_new: never overwrite an existing file as administrator.
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&out)
    {
        let _ = std::io::Write::write_all(&mut f, text.as_bytes());
    }
}
