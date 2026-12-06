//! A small WinHTTP client: HTTPS GET with a size cap, through the system proxy and certificate
//! store. It's the only way this app reaches the network, and only Steam and GitHub are asked for.

use crate::wide;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::w;

/// Steam's relay config is much smaller than this, and an update exe is under 20 MB.
pub const MAX_CONFIG: usize = 8 << 20;
pub const MAX_UPDATE: usize = 32 << 20;
pub const MAX_MANIFEST: usize = 64 << 10;
pub const MAX_SIGNATURE: usize = 4 << 10;

static DECOMPRESSION_ALL: u32 = 3;

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void, what: &str) -> Result<Self, String> {
        if raw.is_null() {
            return Err(last_error(what));
        }
        Ok(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn last_error(what: &str) -> String {
    format!("{what} failed: error {}", unsafe { GetLastError() })
}

/// One host, with its TLS connection kept alive between requests.
pub struct Client {
    // Declared first so it closes before the session it belongs to.
    connection: Handle,
    _session: Handle,
}

// WinHTTP handles may be used from any thread. A client is only ever used by one at a time.
unsafe impl Send for Client {}

impl Client {
    pub fn new(host: &str) -> Result<Self, String> {
        unsafe {
            let session = Handle::new(
                WinHttpOpen(
                    w!("DayShiftResolver"),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    null(),
                    null(),
                    0,
                ),
                "WinHttpOpen",
            )?;
            WinHttpSetTimeouts(session.0, 5_000, 5_000, 5_000, 15_000);
            // GitHub redirects release assets to another HTTPS host. Never allow a redirect down
            // to plain HTTP; the default is already this, but pin it.
            let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
            WinHttpSetOption(
                session.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&raw const policy).cast(),
                4,
            );
            WinHttpSetOption(
                session.0,
                WINHTTP_OPTION_DECOMPRESSION,
                (&raw const DECOMPRESSION_ALL).cast(),
                4,
            );
            let connection = Handle::new(
                WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0),
                "WinHttpConnect",
            )?;
            Ok(Self {
                connection,
                _session: session,
            })
        }
    }

    /// Gets a path, refusing a body larger than `cap` bytes.
    pub fn get(&self, path: &str, cap: usize) -> Result<Vec<u8>, String> {
        unsafe {
            let request = Handle::new(
                WinHttpOpenRequest(
                    self.connection.0,
                    w!("GET"),
                    wide(path).as_ptr(),
                    null(),
                    null(),
                    null(),
                    WINHTTP_FLAG_SECURE,
                ),
                "WinHttpOpenRequest",
            )?;
            if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0 {
                return Err(last_error("WinHttpSendRequest"));
            }
            if WinHttpReceiveResponse(request.0, null_mut()) == 0 {
                return Err(last_error("WinHttpReceiveResponse"));
            }
            let (mut status, mut size) = (0u32, 4u32);
            let query = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
            let status_ptr = (&raw mut status).cast();
            if WinHttpQueryHeaders(request.0, query, null(), status_ptr, &mut size, null_mut()) == 0
            {
                return Err(last_error("WinHttpQueryHeaders"));
            }
            if status != 200 {
                return Err(format!("HTTP {status}"));
            }
            let mut body = Vec::new();
            loop {
                let mut available = 0;
                if WinHttpQueryDataAvailable(request.0, &mut available) == 0 {
                    return Err(last_error("WinHttpQueryDataAvailable"));
                }
                if available == 0 {
                    break;
                }
                let start = body.len();
                if start + available as usize > cap {
                    return Err("response too large".into());
                }
                body.resize(start + available as usize, 0);
                let mut read = 0;
                let target = body[start..].as_mut_ptr().cast();
                if WinHttpReadData(request.0, target, available, &mut read) == 0 {
                    return Err(last_error("WinHttpReadData"));
                }
                body.truncate(start + read as usize);
            }
            Ok(body)
        }
    }

    /// Gets a path and reads it as UTF-8.
    pub fn get_text(&self, path: &str, cap: usize) -> Result<String, String> {
        String::from_utf8(self.get(path, cap)?).map_err(|_| "response is not UTF-8".to_string())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_caps_leave_room_for_each_kind_of_response() {
        const _: () = {
            assert!(super::MAX_CONFIG > super::MAX_MANIFEST);
            assert!(super::MAX_UPDATE > super::MAX_CONFIG);
            assert!(super::MAX_SIGNATURE >= 1024);
        };
    }
}
