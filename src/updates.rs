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

/// Parse `winget upgrade` output. Columns are found from the header line.
pub fn parse_winget(text: &str) -> Vec<Package> {
    // Spinner/progress text is overwritten with '\r'; keep what is visible.
    let lines: Vec<String> = text
        .lines()
        .map(|l| l.rsplit('\r').next().unwrap_or(l).to_string())
        .collect();
    let Some(h) = lines
        .iter()
        .position(|l| l.contains(" Id ") && l.contains("Version") && l.contains("Available"))
    else {
        return vec![];
    };
    let head: Vec<char> = lines[h].chars().collect();
    let col = |name: &str| -> Option<usize> {
        let n: Vec<char> = name.chars().collect();
        (0..head.len()).find(|&i| head[i..].starts_with(&n) && (i == 0 || head[i - 1] == ' '))
    };
    let (Some(id), Some(ver), Some(avail)) = (col("Id"), col("Version"), col("Available")) else {
        return vec![];
    };
    let src = col("Source").unwrap_or(usize::MAX);
    let mut out = vec![];
    for l in lines.iter().skip(h + 1) {
        if l.trim().is_empty() {
            break; // a second table ("explicit targeting") may follow; never touch it
        }
        if l.trim_start().starts_with('-') {
            continue;
        }
        let c: Vec<char> = l.chars().collect();
        let cut = |a: usize, b: usize| {
            c.get(a..b.min(c.len()))
                .map(|s| s.iter().collect::<String>().trim().to_string())
                .unwrap_or_default()
        };
        let p = Package {
            name: cut(0, id),
            id: cut(id, ver),
            current: cut(ver, avail),
            available: cut(avail, src),
            source: if src == usize::MAX {
                String::new()
            } else {
                cut(src, usize::MAX)
            },
            on: true,
        };
        // Truncated ids ("…") would update the wrong package.
        if p.id.is_empty() || p.id.ends_with('…') || p.available.is_empty() || p.id.contains(' ')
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
pub fn install_drivers(ids: &[String]) -> Result<String, String> {
    let out = sys::run_elevated("drivers", ids)?;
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
}
