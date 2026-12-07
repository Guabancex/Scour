//! Recycle Bin through the Windows shell API (all drives).

use crate::clean::Stats;

#[cfg(any(windows, scour_check))]
pub fn run(delete: bool) -> Stats {
    use windows_sys::Win32::UI::Shell::*;
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: null root = all drives; `info` is a valid, sized out-struct.
    if unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) } < 0 {
        return Stats {
            skipped: 1,
            ..Default::default()
        };
    }
    let s = Stats {
        bytes: info.i64Size as u64,
        files: info.i64NumItems as u64,
        ..Default::default()
    };
    if delete && s.files > 0 {
        let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
        // SAFETY: no owner window, null root = all drives.
        if unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), flags) } < 0 {
            return Stats {
                skipped: s.files,
                ..Default::default()
            };
        }
    }
    s
}

#[cfg(not(any(windows, scour_check)))]
pub fn run(_delete: bool) -> Stats {
    Stats::default()
}
