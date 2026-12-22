use super::*;
use std::{ffi::c_void, ptr::null};
use windows_sys::Win32::Networking::WinHttp::*;
struct Http(*mut c_void);
impl Http {
    fn new(h: *mut c_void) -> Option<Self> {
        (!h.is_null()).then(|| Self(h))
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

// Fixed HTTPS endpoints, the Windows trust store and a caller-supplied size cap.
pub fn get(
    host: &str,
    path: &str,
    limit: usize,
    mut progress: impl FnMut(usize) -> bool,
) -> Option<Vec<u8>> {
    unsafe {
        let session = Http::new(WinHttpOpen(
            wide(concat!("Snapink/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000) == 0 {
            return None;
        }
        let conn = Http::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = Http::new(WinHttpOpenRequest(
            conn.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut len = size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut len,
            null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }
        let mut data = Vec::new();
        let mut block = [0u8; 8192];
        loop {
            let mut n = 0;
            if WinHttpReadData(req.0, block.as_mut_ptr().cast(), block.len() as _, &mut n) == 0 {
                return None;
            }
            if n == 0 {
                break;
            }
            if data.len() + n as usize > limit {
                return None;
            }
            data.extend_from_slice(&block[..n as usize]);
            if !progress(data.len()) {
                return None;
            }
        }
        Some(data)
    }
}
