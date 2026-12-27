//! Fetching documents, and new versions of the program.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

const LIMIT: usize = 8 << 20;

pub fn get(url: &str) -> Result<String> {
    fetch(url, LIMIT, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The same, but only until there is enough of it.
pub fn get_until(url: &str, mut enough: impl FnMut(&[u8]) -> bool) -> Result<String> {
    quietly(url, Ask::default(), LIMIT, |b| !enough(b)).and_then(good).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// A question to a service: what is in it may be private, and so may the answer. That one comes with its status,
/// whatever it is, and never from anywhere else than where it was asked.
pub fn ask(url: &str, headers: &[(&str, &str)], form: Option<&str>) -> Result<(u32, String)> {
    let mut h: String = headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
    if headers.iter().any(|(k, v)| [k, v].iter().any(|s| s.contains(['\r', '\n']))) {
        return Err(E_INVALIDARG.into());
    }
    if form.is_some() {
        h += "Content-Type: application/x-www-form-urlencoded\r\n";
    }
    let (code, b) = quietly(url, Ask { headers: h, form, stay: true }, LIMIT, |_| true)?;
    Ok((code, String::from_utf8_lossy(&b).into_owned()))
}
#[derive(Default)]
struct Ask<'a> {
    headers: String,
    /// What is sent along; without it nothing is.
    form: Option<&'a str>,
    /// Do not follow to another address.
    stay: bool,
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// Not more than about `limit` bytes. `so_far` hears how many there are.
pub fn fetch(url: &str, limit: usize, mut so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    let all = quietly(url, Ask::default(), limit, |b| {
        so_far(b.len());
        true
    });
    all.and_then(good)
}
fn good((code, b): (u32, Vec<u8>)) -> Result<Vec<u8>> {
    if code == 200 {
        Ok(b)
    } else {
        Err(Error::new(status(code), format!("HTTP {code}")))
    }
}
/// Whatever follows the host may be private, so the log does not hear of it.
fn quietly(url: &str, ask: Ask, limit: usize, more: impl FnMut(&[u8]) -> bool) -> Result<(u32, Vec<u8>)> {
    let host = || url.split("//").nth(1).and_then(|r| r.split(['/', '?', '#']).next()).and_then(|h| h.rsplit('@').next()).unwrap_or("?").to_string();
    let stay = ask.stay;
    let r = load(url, ask, limit, more).inspect_err(|e| crate::log::warn(format!("fetching from {}: {e}", host())));
    r.inspect(|(code, _)| {
        // A service that is asked may well say "not yet".
        if *code != 200 && !stay {
            crate::log::warn(format!("fetching from {}: HTTP {code}", host()))
        }
    })
}
fn load(url: &str, ask: Ask, limit: usize, mut more: impl FnMut(&[u8]) -> bool) -> Result<(u32, Vec<u8>)> {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        // Nothing the shell fetches has a reason to travel unencrypted.
        if u.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
            return Err(E_INVALIDARG.into());
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        let path = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszUrlPath.0, wide.as_ptr_range().end.offset_from(u.lpszUrlPath.0) as usize));
        let agent = HSTRING::from(concat!("Smooth/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 5000, 10000)?;
        // No compression: with it, reading fails on some machines, and the documents are small.
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, if ask.form.is_some() { w!("POST") } else { w!("GET") }, &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        if ask.stay {
            WinHttpSetOption(Some(r.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes()))?;
        }
        if !ask.headers.is_empty() {
            WinHttpAddRequestHeaders(r.0, &ask.headers.encode_utf16().collect::<Vec<_>>(), WINHTTP_ADDREQ_FLAG_ADD)?;
        }
        let form = ask.form.unwrap_or("");
        WinHttpSendRequest(r.0, None, (!form.is_empty()).then_some(form.as_ptr() as _), form.len() as u32, form.len() as u32, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        let mut out = vec![];
        let mut b = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            if n == 0 || out.len() > limit {
                break;
            }
            out.extend_from_slice(&b[..n as usize]);
            if !more(&out) {
                break;
            }
        }
        Ok((code, out))
    }
}
