//! CleanerML (.xml) cleaners, the open XML format for cleaning rules. Put .xml files in
//! Scour's rules folder (%LOCALAPPDATA%\Scour\cleaners) next to your .toml rules.
//! Same policy as the Winapp2 list: only plain file deletes are used, registry actions are
//! ignored, and any option Scour can't honour exactly (regex filters, truncate, ini/json/sqlite
//! edits, deep scans) is skipped rather than guessed. Options with a warning need Expert mode.

use crate::{clean, winapp2};
use std::path::{Path, PathBuf};

type Pattern = (PathBuf, Vec<String>, bool);

/// Load one .xml file; options for apps not found on this PC are left out.
pub fn load(file: &Path) -> Vec<clean::Target> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return vec![];
    };
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    parse(&text, &name, winapp2::exists).unwrap_or_else(|e| {
        crate::sys::log(&format!("rule file {} ignored: {e}", file.display()));
        vec![]
    })
}

fn for_windows(n: roxmltree::Node) -> bool {
    n.attribute("os")
        .is_none_or(|o| o.eq_ignore_ascii_case("windows"))
}

fn child_text<'a>(n: roxmltree::Node<'a, 'a>, tag: &str) -> Option<&'a str> {
    n.children()
        .find(|c| c.has_tag_name(tag))
        .and_then(|c| c.text())
        .map(str::trim)
}

pub fn parse(
    text: &str,
    file: &str,
    dir_exists: impl Fn(&str) -> bool,
) -> Result<Vec<clean::Target>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("cleaner") {
        return Err("not a CleanerML file (no <cleaner>)".into());
    }
    if !for_windows(root) {
        return Ok(vec![]);
    }
    let cid = root.attribute("id").unwrap_or("custom");
    let clabel = child_text(root, "label").unwrap_or(cid);
    // Multi-value variables: <var name="x"><value>…</value></var>, used as $$x$$.
    let mut vars: Vec<(String, Vec<String>)> = vec![
        (
            "ProgramFiles".into(),
            vec!["%ProgramFiles%".into(), "%ProgramW6432%".into()],
        ),
        (
            "CommonProgramFiles".into(),
            vec!["%CommonProgramFiles%".into(), "%CommonProgramW6432%".into()],
        ),
    ];
    for v in root.children().filter(|c| c.has_tag_name("var")) {
        let vals = v
            .children()
            .filter(|c| c.has_tag_name("value") && for_windows(*c))
            .filter_map(|c| c.text())
            .map(|s| s.trim().to_string())
            .collect();
        vars.push((v.attribute("name").unwrap_or_default().to_string(), vals));
    }
    let mut out = vec![];
    'option: for o in root
        .children()
        .filter(|c| c.has_tag_name("option") && for_windows(*c))
    {
        let mut pats: Vec<Pattern> = vec![];
        for a in o.children().filter(|c| c.has_tag_name("action")) {
            if !for_windows(a) || a.attribute("command") == Some("winreg") {
                continue;
            }
            let filtered = ["regex", "nregex", "wholeregex", "nwholeregex"]
                .iter()
                .any(|k| a.attribute(*k).is_some())
                || a.attribute("type").is_some_and(|t| t != "f");
            if a.attribute("command") != Some("delete") || filtered {
                continue 'option;
            }
            for p in paths(a.attribute("path").unwrap_or_default(), &vars) {
                let Some(pat) = pattern(&p, a.attribute("search").unwrap_or("file")) else {
                    continue 'option;
                };
                pats.push(pat);
            }
        }
        pats.retain(|(d, _, _)| dir_exists(&d.to_string_lossy()));
        if pats.is_empty() {
            continue;
        }
        let olabel = child_text(o, "label").unwrap_or("Files");
        let mut t = clean::community(
            format!("cml-{cid}-{}", o.attribute("id").unwrap_or(olabel)),
            format!("{clabel}: {olabel}"),
            format!(
                "{} From your rule file {file}. Press Analyze and check the file list before cleaning.",
                child_text(o, "description").unwrap_or_default()
            )
            .trim()
            .to_string(),
            pats,
        );
        t.expert = child_text(o, "warning").is_some();
        out.push(t);
    }
    Ok(out)
}

/// Every concrete path for one action: $$var$$ values multiplied out, then ~, $x, ${x} and %x% expanded.
fn paths(raw: &str, vars: &[(String, Vec<String>)]) -> Vec<String> {
    let mut todo = vec![raw.replace('/', "\\")];
    let mut done = vec![];
    while let Some(p) = todo.pop() {
        let Some(a) = p.find("$$") else {
            done.push(env(&p));
            continue;
        };
        let Some(b) = p[a + 2..].find("$$") else {
            continue; // unterminated: drop
        };
        let name = &p[a + 2..a + 2 + b];
        // Unknown variable: drop the path rather than guess.
        if let Some((_, vals)) = vars.iter().find(|(n, _)| n == name) {
            for v in vals {
                todo.push(format!("{}{}{}", &p[..a], v, &p[a + 4 + b..]));
            }
        }
    }
    done
}

/// Unix-style variables to %x%, then Scour's usual expansion (env vars plus Windows folders).
fn env(p: &str) -> String {
    let mut s = String::new();
    let mut rest = p;
    if let Some(r) = rest.strip_prefix('~') {
        s.push_str("%USERPROFILE%");
        rest = r;
    }
    while let Some(i) = rest.find('$') {
        s.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let (name, skip) = if let Some(b) = after.strip_prefix('{').and_then(|x| x.find('}')) {
            (&after[1..=b], b + 2)
        } else {
            let n = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(after.len());
            (&after[..n], n)
        };
        if name.is_empty() {
            s.push('$');
        } else {
            s.push_str(&format!("%{name}%"));
        }
        rest = &after[skip..];
    }
    s.push_str(rest);
    let s = s.replace("%LocalAppDataLow%", "%LocalLowAppData%");
    winapp2::expand(&s)
}

/// Turn one expanded path into a Scour file rule, or None if it can't be done safely.
fn pattern(p: &str, search: &str) -> Option<Pattern> {
    let p = p.trim_end_matches('\\');
    let abs = p.len() > 3 && p.as_bytes()[1] == b':' && !p.contains('%') && !p.contains('$');
    // [a-z] classes aren't supported by Scour's matcher: skip rather than match the wrong files.
    if !abs || p.contains('[') {
        return None;
    }
    let (dir, pats, recurse) = match search {
        "file" | "glob" => {
            let (d, f) = p.rsplit_once('\\')?;
            (d, vec![f.to_string()], false)
        }
        "walk.files" | "walk.all" | "walk.top" => (p, vec!["*".to_string()], true),
        _ => return None, // deep scans and anything new
    };
    // Never empty a whole top-level folder.
    if winapp2::too_broad(dir) && (recurse || pats.iter().any(|x| x == "*")) {
        return None;
    }
    Some((PathBuf::from(dir), pats, recurse))
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_safe_options_and_skips_the_rest() {
        unsafe { std::env::set_var("SCOUR_T", "C:\\T") };
        let xml = r#"<?xml version="1.0"?>
<cleaner id="foo" os="windows">
  <label>Foo</label>
  <var name="base"><value>$SCOUR_T\Foo</value><value>${SCOUR_T}\Foo2</value><value os="linux">~/.foo</value></var>
  <option id="cache"><label>Cache</label><description>Web cache.</description>
    <action command="delete" search="walk.files" path="$$base$$\Cache"/>
    <action command="delete" search="glob" path="%SCOUR_T%\Foo\*.log"/>
    <action command="winreg" path="HKCU\Software\Foo"/>
  </option>
  <option id="hist"><label>History</label><warning>Careful</warning>
    <action command="delete" search="file" path="$SCOUR_T/Foo/history.dat"/>
  </option>
  <option id="db"><label>Vacuum</label>
    <action command="sqlite.vacuum" search="file" path="$SCOUR_T\Foo\a.db"/>
  </option>
  <option id="rx"><label>Regex</label>
    <action command="delete" search="walk.files" path="$SCOUR_T\Foo" regex="\.tmp$"/>
  </option>
  <option id="gone"><label>Missing app</label>
    <action command="delete" search="walk.files" path="C:\Nope"/>
  </option>
  <option id="lin"><label>Linux only</label>
    <action command="delete" search="file" path="~/.x" os="linux"/>
  </option>
  <option id="mac" os="macos"><label>Mac only</label>
    <action command="delete" search="file" path="$SCOUR_T\Foo\x"/>
  </option>
  <option id="cls"><label>Char class</label>
    <action command="delete" search="glob" path="$SCOUR_T\Foo\a[0-9].dbb"/>
  </option>
</cleaner>"#;
        let t = super::parse(xml, "foo.xml", |d| d.starts_with("C:\\T")).unwrap();
        let ids: Vec<_> = t.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["cml-foo-cache", "cml-foo-hist"]);
        assert_eq!(t[0].name, "Foo: Cache");
        assert_eq!(t[0].patterns.len(), 3);
        assert!(
            t[0].patterns
                .iter()
                .any(|p| p.0 == std::path::Path::new("C:\\T\\Foo2\\Cache") && p.2)
        );
        assert!(t[0].patterns.iter().any(|p| p.1 == ["*.log"] && !p.2));
        assert!(!t[0].expert && t[1].expert);
        assert_eq!(t[1].patterns[0].1, ["history.dat"]);
        let linux = r#"<cleaner id="x" os="linux"><option id="a"><action command="delete" search="file" path="~/.x"/></option></cleaner>"#;
        assert!(super::parse(linux, "x.xml", |_| true).unwrap().is_empty());
        assert!(super::parse("<nope/>", "x.xml", |_| true).is_err());
    }
}
