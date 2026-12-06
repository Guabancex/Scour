//! System Restore and Drive Wiper. Admin parts run in an elevated copy of Scour (see `elevated.rs`).

use crate::sys;

#[derive(Clone)]
pub struct Point {
    pub seq: i64,
    pub desc: String,
    pub time: String,
}

/// Listing restore points has no simple native call (it's WMI), so this one stays PowerShell,
/// run inside the elevated Scour, inline, read-only.
pub const LIST_SCRIPT: &str = "ConvertTo-Json -Compress -InputObject @(Get-ComputerRestorePoint | ForEach-Object { [pscustomobject]@{ Seq=[int64]$_.SequenceNumber; Desc=$_.Description; Time=$_.ConvertToDateTime($_.CreationTime).ToString('yyyy-MM-dd HH:mm') } })";

pub fn parse_points(text: &str) -> Vec<Point> {
    let mut v: Vec<Point> = sys::json_list(text)
        .iter()
        .map(|p| Point {
            seq: p["Seq"].as_i64().unwrap_or(0),
            desc: p["Desc"].as_str().unwrap_or_default().into(),
            time: p["Time"].as_str().unwrap_or_default().into(),
        })
        .collect();
    v.sort_by_key(|p| -p.seq);
    v
}

pub fn restore_points() -> Result<Vec<Point>, String> {
    sys::run_elevated("restore-list", &[]).map(|t| parse_points(&t))
}

/// Make a restore point, then list them. Ok((points, created)).
pub fn create_point() -> Result<(Vec<Point>, bool), String> {
    let out = sys::run_elevated("restore-create", &[])?;
    let (flag, json) = out.split_once('\n').unwrap_or((&out, "[]"));
    Ok((parse_points(json), flag.trim() == "NEW"))
}

pub fn delete_point(seq: i64) -> Result<Vec<Point>, String> {
    sys::run_elevated("restore-delete", &[seq.to_string()]).map(|t| parse_points(&t))
}

pub fn open_system_restore() {
    let _ = sys::hidden("rstrui.exe").spawn();
}

#[derive(Clone)]
pub struct Drive {
    pub letter: String,
    pub size: u64,
    pub free: u64,
    /// "SSD", "HDD" or "" when Windows can't tell.
    pub media: String,
}

/// Wipe free space so deleted files can't be recovered.
/// Hard drives: Windows' `cipher /w` overwrites free space. SSDs: a TRIM pass asks the drive
/// to erase freed blocks (overwriting doesn't reach an SSD's old cells).
pub fn wipe_free_space(d: &Drive, as_hdd: bool) -> Result<String, String> {
    let l = &d.letter;
    if as_hdd {
        sys::run_elevated("wipe", std::slice::from_ref(l))?;
        Ok(format!("Free space on {l}: was overwritten."))
    } else {
        sys::run_elevated("trim", std::slice::from_ref(l))?;
        Ok(format!(
            "{l}: was asked to erase all freed blocks (TRIM). Most SSDs do this right away; recovery is then very unlikely but not guaranteed."
        ))
    }
}

#[cfg(any(windows, scour_check))]
mod win {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::*;
    use windows_sys::Win32::System::Restore::*;

    const DRIVE_FIXED: u32 = 3;

    /// SSD or HDD from the drive's "seek penalty" (spinning disks have one).
    fn media(letter: char) -> String {
        let path = sys::wide(&format!("\\\\.\\{letter}:"));
        // SAFETY: NUL-terminated path; no access rights needed for a property query.
        let h = unsafe {
            CreateFileW(
                path.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return String::new();
        }
        let q = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceSeekPenaltyProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        let mut d = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
        let mut n = 0u32;
        // SAFETY: in/out buffers sized by their types; handle closed below.
        let ok = unsafe {
            let r = DeviceIoControl(
                h,
                IOCTL_STORAGE_QUERY_PROPERTY,
                (&q as *const STORAGE_PROPERTY_QUERY).cast(),
                size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                (&mut d as *mut DEVICE_SEEK_PENALTY_DESCRIPTOR).cast(),
                size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
                &mut n,
                std::ptr::null_mut(),
            );
            CloseHandle(h);
            r != 0
        };
        match (ok, d.IncursSeekPenalty != 0) {
            (false, _) => String::new(),
            (true, true) => "HDD".into(),
            (true, false) => "SSD".into(),
        }
    }

    pub fn drives() -> Vec<Drive> {
        // SAFETY: no arguments.
        let mask = unsafe { GetLogicalDrives() };
        let mut out = vec![];
        for (i, l) in ('A'..='Z').enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            let root = sys::wide(&format!("{l}:\\"));
            // SAFETY: NUL-terminated root path.
            if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
                continue;
            }
            let (mut free, mut total) = (0u64, 0u64);
            // SAFETY: valid out-pointers; the third output is optional.
            if unsafe {
                GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
            } == 0
            {
                continue;
            }
            out.push(Drive {
                letter: l.to_string(),
                size: total,
                free,
                media: media(l),
            });
        }
        out
    }

    /// Create a restore point (needs administrator). Windows may skip it if one was made in the last 24 hours.
    pub fn create_restore_point(desc: &str) -> Result<(), String> {
        let mut info = RESTOREPOINTINFOW {
            dwEventType: BEGIN_SYSTEM_CHANGE,
            dwRestorePtType: MODIFY_SETTINGS,
            llSequenceNumber: 0,
            szDescription: [0; 256],
        };
        for (i, c) in desc.encode_utf16().take(255).enumerate() {
            info.szDescription[i] = c;
        }
        let mut st = STATEMGRSTATUS::default();
        // SAFETY: valid in/out structs.
        if unsafe { SRSetRestorePointW(&info, &mut st) } == 0 {
            return Err(format!(
                "Windows could not create a restore point (code {}). System Protection may be off for this drive.",
                { st.nStatus }
            ));
        }
        info.dwEventType = END_SYSTEM_CHANGE;
        info.llSequenceNumber = st.llSequenceNumber;
        // SAFETY: as above.
        unsafe { SRSetRestorePointW(&info, &mut st) };
        Ok(())
    }

    pub fn remove_restore_point(seq: u32) -> Result<(), String> {
        // SAFETY: plain number argument.
        match unsafe { SRRemoveRestorePoint(seq) } {
            0 => Ok(()),
            c => Err(format!("Windows refused to delete it (code {c}).")),
        }
    }
}

#[cfg(any(windows, scour_check))]
pub use win::*;

#[cfg(not(any(windows, scour_check)))]
pub fn drives() -> Vec<Drive> {
    vec![]
}
#[cfg(not(any(windows, scour_check)))]
pub fn create_restore_point(_: &str) -> Result<(), String> {
    Err("Windows only".into())
}
#[cfg(not(any(windows, scour_check)))]
pub fn remove_restore_point(_: u32) -> Result<(), String> {
    Err("Windows only".into())
}
