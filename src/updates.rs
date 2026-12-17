//! Software Updater (winget) and Driver Updater (Windows Update).

use crate::sys;

#[derive(Clone)]
pub struct Package {
    pub name: String,
    pub id: String,
    pub current: String,
    pub available: String,
    /// winget source the update comes from ("winget" or "msstore").
    pub source: String,
    pub on: bool,
}

/// Display width of a character: CJK and other wide characters take two columns in the
/// console, which is how winget pads its table.
fn width(c: char) -> usize {
    unicode_width::UnicodeWidthChar::width(c).unwrap_or(0)
}

/// Parse `winget upgrade` output in any Windows language. The table is found by its
/// dashed separator line; columns start where the words of the header line above it start
/// (header names are translated, their positions are not). Positions are counted in
/// display columns, so wide (CJK) app names don't shift the table.
pub fn parse_winget(text: &str) -> Vec<Package> {
    // Spinner/progress text is overwritten with '\r'; keep what is visible.
    let lines: Vec<String> = text
        .lines()
        .map(|l| l.rsplit('\r').next().unwrap_or(l).to_string())
        .collect();
    let Some(d) = lines.iter().position(|l| {
        let t = l.trim();
        t.len() >= 20 && t.chars().all(|c| c == '-')
    }) else {
        return vec![];
    };
    let Some(head) = d.checked_sub(1).map(|h| &lines[h]) else {
        return vec![];
    };
    // Display column where each header word starts.
    let mut starts = vec![];
    let (mut x, mut prev) = (0, ' ');
    for c in head.chars() {
        if c != ' ' && prev == ' ' {
            starts.push(x);
        }
        x += width(c);
        prev = c;
    }
    // Name, Id, Version, Available and optionally Source.
    if !(4..=5).contains(&starts.len()) {
        return vec![];
    }
    let end = |k: usize| starts.get(k + 1).copied().unwrap_or(usize::MAX);
    let mut out = vec![];
    for l in lines.iter().skip(d + 1) {
        if l.trim().is_empty() {
            break; // a second table ("explicit targeting") may follow; never touch it
        }
        // Split the row at the column positions, counting display width.
        let mut cols = vec![String::new(); starts.len()];
        let mut x = 0;
        for c in l.chars() {
            let k = starts.iter().rposition(|&s| s <= x).unwrap_or(0);
            cols[k].push(c);
            x += width(c);
        }
        let cell = |k: usize| cols.get(k).map_or(String::new(), |c| c.trim().to_string());
        let _ = end;
        let current = cell(2);
        let p = Package {
            name: cell(0),
            id: cell(1),
            available: cell(3),
            source: cell(4),
            // "Unknown" (in any language) has no digits: leave it for the user to tick.
            on: current.chars().any(|c| c.is_ascii_digit()),
            current,
        };
        // A row that isn't a package (summary line), or a truncated id ("…") that would
        // update the wrong package.
        if p.id.is_empty()
            || p.id.ends_with('…')
            || p.available.is_empty()
            || p.id.contains(' ')
            || !p.available.chars().any(|c| c.is_ascii_digit())
        {
            continue;
        }
        out.push(p);
    }
    out
}

pub fn outdated() -> Result<Vec<Package>, String> {
    let (_, text) = sys::output(
        "winget.exe",
        &[
            "upgrade",
            // Every source (winget and Microsoft Store), and apps whose installed
            // version Windows can't read ("Unknown").
            "--include-unknown",
            "--disable-interactivity",
            "--accept-source-agreements",
        ],
    )
    .ok_or("winget (App Installer) is not available on this PC.")?;
    Ok(parse_winget(&text))
}

pub fn update(p: &Package) -> bool {
    let source = if p.source.is_empty() {
        "winget"
    } else {
        &p.source
    };
    sys::output(
        "winget.exe",
        &[
            "upgrade",
            "--id",
            &p.id,
            "-e",
            "--silent",
            "--include-unknown",
            "--source",
            source,
            "--disable-interactivity",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ],
    )
    .is_some_and(|(ok, _)| ok)
}

#[derive(Clone)]
pub struct Driver {
    pub id: String,
    pub title: String,
    pub date: String,
    pub class: String,
    pub current: String,
    pub on: bool,
}

const SEARCH: &str = "$s=New-Object -ComObject Microsoft.Update.Session; $r=$s.CreateUpdateSearcher().Search(\"IsInstalled=0 and Type='Driver' and IsHidden=0\");";

pub fn drivers() -> Result<Vec<Driver>, String> {
    let script = format!(
        "{SEARCH} $inst=@(Get-CimInstance Win32_PnPSignedDriver | Select-Object HardWareID,DriverVersion,DriverDate); \
         ConvertTo-Json -Compress -InputObject @($r.Updates | ForEach-Object {{ $u=$_; $c=$inst | Where-Object {{ $_.HardWareID -and $_.HardWareID -eq $u.DriverHardwareID }} | Select-Object -First 1; \
         [pscustomobject]@{{ Id=$u.Identity.UpdateID; Title=$u.Title; Class=[string]$u.DriverClass; \
         Date=$(if($u.DriverVerDate){{$u.DriverVerDate.ToString('yyyy-MM-dd')}}else{{''}}); \
         Current=$(if($c){{\"$($c.DriverVersion) ($(if($c.DriverDate){{$c.DriverDate.ToString('yyyy-MM-dd')}}))\"}}else{{''}}) }} }})"
    );
    let text = sys::ps(&script)
        .ok_or("Windows Update could not be searched. Check your internet connection.")?;
    Ok(sys::json_list(&text)
        .iter()
        .map(|v| {
            let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            // Nothing pre-selected: Windows Update sometimes offers older generic drivers.
            Driver {
                id: s("Id"),
                title: s("Title"),
                date: s("Date"),
                class: s("Class"),
                current: s("Current"),
                on: false,
            }
        })
        .collect())
}

/// PowerShell that installs the chosen drivers through Windows Update (run by the elevated Scour).
pub fn install_script(ids: &[String]) -> String {
    let list = ids
        .iter()
        .map(|i| sys::ps_quote(i))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{SEARCH} $want=@({list}); $c=New-Object -ComObject Microsoft.Update.UpdateColl; \
         foreach($u in $r.Updates){{ if($want -contains $u.Identity.UpdateID){{ [void]$c.Add($u) }} }}; \
         if($c.Count -eq 0){{ 'NONE'; return }}; $d=$s.CreateUpdateDownloader(); $d.Updates=$c; [void]$d.Download(); \
         $i=$s.CreateUpdateInstaller(); $i.Updates=$c; $res=$i.Install(); \"$($res.ResultCode)|$($res.RebootRequired)\""
    )
}

/// Install the chosen drivers (one administrator prompt). A restore point is made first.
/// `force`: go on even if Windows makes no new restore point (the user agreed).
pub fn install_drivers(ids: &[String], force: bool) -> Result<String, String> {
    let mut args = ids.to_vec();
    if force {
        args.insert(0, "force".into());
    }
    let out = sys::run_elevated("drivers", &args)?;
    let (code, reboot) = out.trim().split_once('|').unwrap_or((out.trim(), "False"));
    let mut msg = match code {
        "2" => "Drivers installed.".to_string(),
        "3" => "Some drivers installed; others failed.".to_string(),
        "NONE" => "Those updates are no longer offered.".to_string(),
        _ => "Windows Update could not install the drivers.".to_string(),
    };
    if reboot == "True" {
        msg += " Restart your PC to finish.";
    }
    Ok(msg)
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_winget_table() {
        let t = "   - \r   \\ \rName               Id                 Version   Available Source\n\
                 ----------------------------------------------------------------\n\
                 7-Zip 23.01 (x64)  7zip.7zip          23.01     24.08     winget\n\
                 Very Long Name Tha Some.Truncated.Id… 1.0       2.0       winget\n\
                 Discord            Discord.Discord    Unknown   1.0.9     winget\n\
                 WhatsApp           9NKSQGP7F2NH       2.24      2.25      msstore\n\
                 4 upgrades available.\n";
        let p = super::parse_winget(t);
        assert_eq!(p.len(), 3);
        assert_eq!(
            (p[1].current.as_str(), p[1].source.as_str()),
            ("Unknown", "winget")
        );
        assert_eq!(
            (p[2].id.as_str(), p[2].source.as_str()),
            ("9NKSQGP7F2NH", "msstore")
        );
        assert_eq!(
            (
                p[0].id.as_str(),
                p[0].current.as_str(),
                p[0].available.as_str()
            ),
            ("7zip.7zip", "23.01", "24.08")
        );
    }

    #[test]
    fn winget_table_in_german_with_wide_names() {
        // German headers, and a Chinese app name (two console columns per character).
        let t = "Name               ID                 Version   Verfügbar Quelle\n\
                 -------------------------------------------------------------------\n\
                 7-Zip 23.01 (x64)  7zip.7zip          23.01     24.08     winget\n\
                 微信               Tencent.WeChat     3.9.1     3.9.12    winget\n\
                 Discord            Discord.Discord    Unbekannt 1.0.9     winget\n\
                 3 Aktualisierungen verfügbar.\n";
        let p = super::parse_winget(t);
        assert_eq!(p.len(), 3);
        assert_eq!(
            (
                p[1].id.as_str(),
                p[1].current.as_str(),
                p[1].available.as_str()
            ),
            ("Tencent.WeChat", "3.9.1", "3.9.12")
        );
        assert!(p[0].on && !p[2].on, "unknown versions start unticked");
    }
}
