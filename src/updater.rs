//! Update check: Scour's only own network use. Asks GitHub for the latest release at most
//! once a day (switch in Settings). Sends nothing but a normal HTTPS request; never downloads
//! or installs anything by itself — it only offers to open the release page.

use crate::{settings, sys};

/// "1.10.0" > "1.9.2"; ignores a leading "v" and anything after "-".
pub fn newer(latest: &str, current: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split('-')
            .next()
            .unwrap_or_default()
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    parts(latest) > parts(current)
}

/// Check if due. Returns (version, page URL) when a newer release exists.
pub fn check_if_due() -> Option<(String, String)> {
    let s = settings::load();
    if !s.update_check || sys::REPO.is_empty() {
        return None;
    }
    if sys::now().saturating_sub(s.last_update_check) >= 86_400 {
        if let Some(body) = get(
            "api.github.com",
            &format!("/repos/{}/releases/latest", sys::REPO),
            1 << 20,
        ) && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body)
        {
            let tag = v["tag_name"].as_str().unwrap_or_default().to_string();
            let url = v["html_url"].as_str().unwrap_or_default().to_string();
            settings::update(|st| {
                st.latest_version = tag;
                st.latest_url = url;
            });
        }
        settings::update(|st| st.last_update_check = sys::now());
    }
    let s = settings::load();
    let ok_url = s
        .latest_url
        .starts_with(&format!("https://github.com/{}/", sys::REPO));
    (ok_url && newer(&s.latest_version, sys::VERSION)).then(|| {
        (
            s.latest_version.trim_start_matches('v').to_string(),
            s.latest_url,
        )
    })
}

/// HTTPS GET with WinHTTP (respects the system proxy). None on any failure or if the body exceeds `max`.
#[cfg(any(windows, scour_check))]
pub fn get(host: &str, path: &str, max: usize) -> Option<Vec<u8>> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let w = sys::wide;
    struct H(*mut core::ffi::c_void);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: handle from WinHTTP, closed once.
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    let agent = w(&format!("Scour/{}", sys::VERSION));
    // SAFETY: all strings are NUL-terminated and outlive each call; handles are closed by H.
    unsafe {
        let session = H(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ));
        if session.0.is_null() {
            return None;
        }
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 10000);
        let conn = H(WinHttpConnect(
            session.0,
            w(host).as_ptr(),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        let req = H(WinHttpOpenRequest(
            conn.0,
            w("GET").as_ptr(),
            w(path).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return None;
        }
        let headers = w("Accept: application/vnd.github+json\r\n");
        if WinHttpSendRequest(req.0, headers.as_ptr(), u32::MAX, std::ptr::null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0
        {
            return None;
        }
        let (mut code, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut code as *mut u32).cast(),
            &mut len,
            std::ptr::null_mut(),
        );
        if code != 200 {
            return None;
        }
        let mut body = vec![];
        let mut buf = [0u8; 8192];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0
                || n == 0
            {
                break;
            }
            body.extend_from_slice(&buf[..n as usize]);
            if body.len() > max {
                return None;
            }
        }
        Some(body)
    }
}

#[cfg(not(any(windows, scour_check)))]
pub fn get(_: &str, _: &str, _: usize) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_compare() {
        assert!(super::newer("v3.0.1", "3.0.0"));
        assert!(super::newer("3.10.0", "3.9.9"));
        assert!(!super::newer("v3.0.0", "3.0.0"));
        assert!(!super::newer("v2.9.0-beta", "3.0.0"));
    }
}
