//! Command line, for scripts and Task Scheduler. Run `Scour.exe --help` from a terminal.

use crate::{clean, sys, ui::size};

const HELP: &str = "Scour command line

  Scour.exe --list                    List everything Scour can clean (id, group, name)
  Scour.exe --preview <ids|--defaults> Show what would be removed, without deleting
  Scour.exe --clean <ids|--defaults>   Clean the given items (ids from --list)
  Scour.exe --shred <file or folder>   Overwrite and delete (asks first; add --yes to skip)
  Scour.exe --help                     This text

--defaults means the items ticked by default in Custom Clean.
Expert-only items need Expert mode turned on in Settings.";

fn pick(args: &[String]) -> Result<Vec<clean::Target>, String> {
    let all = clean::targets();
    let expert = crate::settings::load().expert;
    if args.iter().any(|a| a == "--defaults") {
        return Ok(all.into_iter().filter(|t| t.default_on).collect());
    }
    let mut out = vec![];
    for id in args.iter().filter(|a| !a.starts_with("--")) {
        let t = all
            .iter()
            .find(|t| t.id == *id)
            .ok_or(format!("Unknown id: {id} (see --list)"))?;
        if t.expert && !expert {
            return Err(format!("{id} needs Expert mode (Settings > Expert mode)"));
        }
        out.push(t.clone());
    }
    if out.is_empty() {
        return Err("Name what to clean, or use --defaults. See --help.".into());
    }
    Ok(out)
}

/// Handle a command line. Returns false if the arguments aren't a command (start the app).
pub fn main(args: &[String]) -> bool {
    let Some(cmd) = args.first().map(String::as_str) else {
        return false;
    };
    let rest = &args[1..];
    match cmd {
        "--help" | "-h" | "/?" => {
            sys::attach_console();
            println!("{HELP}");
        }
        "--list" => {
            sys::attach_console();
            for t in clean::targets() {
                let flag = if t.expert {
                    " [expert]"
                } else if t.admin {
                    " [admin]"
                } else {
                    ""
                };
                println!("{:<28} {:<10} {}{flag}", t.id, t.group, t.name);
            }
        }
        "--preview" | "--clean" => {
            sys::attach_console();
            let delete = cmd == "--clean";
            let items = match pick(rest) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let Some(_lock) = clean::lock() else {
                eprintln!("Another clean is running. Try again in a minute.");
                std::process::exit(3);
            };
            let mut total = clean::Stats::default();
            for t in &items {
                let s = clean::run(t, delete);
                println!(
                    "{:<28} {:>10}  {} files{}",
                    t.id,
                    size(s.bytes),
                    s.files,
                    if s.skipped > 0 {
                        format!(", {} skipped", s.skipped)
                    } else {
                        String::new()
                    }
                );
                if delete {
                    clean::receipt(&format!("{} ({}) [command line]", t.name, t.id), &s);
                }
                total.add(&s);
            }
            println!(
                "{} {} in {} files",
                if delete { "Freed" } else { "Would free" },
                size(total.bytes),
                total.files
            );
        }
        "--shred" => {
            let yes = rest.iter().any(|a| a == "--yes");
            let paths: Vec<&String> = rest.iter().filter(|a| !a.starts_with("--")).collect();
            if paths.is_empty() {
                return true;
            }
            let names = paths
                .iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            if !yes
                && !sys::ask(&format!(
                    "Shred permanently?\n\n{names}\n\nThe data is overwritten before deleting. This can't be undone."
                ))
            {
                return true;
            }
            let (mut n, mut b, mut bad) = (0, 0, 0);
            for p in paths {
                let (a, c, d) = crate::shred::shred(std::path::Path::new(p));
                (n, b, bad) = (n + a, b + c, bad + d);
            }
            let mut msg = format!("Shredded {n} files ({}).", size(b));
            if bad > 0 {
                msg += &format!(" {bad} could not be shredded (in use or protected).");
            }
            sys::info(&msg);
        }
        _ => return false,
    }
    true
}
