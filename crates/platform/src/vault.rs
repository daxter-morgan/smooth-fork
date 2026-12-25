//! Encryption for what is kept on the disk. Windows does it (DPAPI), with a key that belongs to the
//! account of the user: there is no password to remember, and none in this program. It keeps out other
//! accounts, and whoever gets hold of the disk or a backup. It does not keep out a program that runs as
//! the same user, because Windows would open it for that one too.
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;

/// What a locked file begins with. Anything else was written before there was a lock.
const MARK: &[u8] = b"SMOOTH-LOCKED-1\n";
/// The same for a piece of text in a file that is otherwise readable.
const PREFIX: &str = "locked:";

/// Hand bytes to one of the two functions and take over what comes back.
fn through(input: &[u8], f: impl FnOnce(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> Result<()>) -> Result<Vec<u8>> {
    let len = u32::try_from(input.len()).map_err(|_| Error::from(E_INVALIDARG))?;
    let from = CRYPT_INTEGER_BLOB { cbData: len, pbData: input.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB::default();
    f(&from, &mut to)?;
    if to.pbData.is_null() {
        return Ok(vec![]);
    }
    unsafe {
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Ok(out)
    }
}
fn protect(b: &[u8]) -> Result<Vec<u8>> {
    through(b, |i, o| unsafe { CryptProtectData(i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o) })
}
fn unprotect(b: &[u8]) -> Result<Vec<u8>> {
    through(b, |i, o| unsafe { CryptUnprotectData(i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o) })
}

pub fn is_locked(b: &[u8]) -> bool {
    b.starts_with(MARK)
}
pub fn lock(plain: &[u8]) -> Result<Vec<u8>> {
    Ok([MARK, &protect(plain)?].concat())
}
/// What was never locked comes back as it is. Fails if it was damaged or belongs to another account.
pub fn unlock(b: Vec<u8>) -> Result<Vec<u8>> {
    match b.strip_prefix(MARK) {
        Some(b) => unprotect(b),
        None => Ok(b),
    }
}

pub fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    unlock(std::fs::read(path)?).map_err(std::io::Error::other)
}
/// Never writes anything readable: without a lock there is no file.
pub fn write(path: &Path, plain: &[u8]) -> std::io::Result<()> {
    smooth_core::store::write_atomic(path, &lock(plain).map_err(std::io::Error::other)?)
}

pub fn is_locked_text(s: &str) -> bool {
    s.starts_with(PREFIX)
}
/// Text that is locked already stays as it is.
pub fn lock_text(s: &str) -> Result<String> {
    if is_locked_text(s) {
        return Ok(s.into());
    }
    Ok(protect(s.as_bytes())?.iter().fold(PREFIX.to_string(), |t, b| t + &format!("{b:02x}")))
}
/// Text that was not locked, or cannot be opened, comes back as it is.
pub fn unlock_text(s: &str) -> String {
    let open = || {
        let hex = s.strip_prefix(PREFIX)?.as_bytes();
        let (pairs, []) = hex.as_chunks::<2>() else { return None };
        let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        let b = pairs.iter().map(|p| Some(digit(p[0])? << 4 | digit(p[1])?)).collect::<Option<Vec<u8>>>()?;
        String::from_utf8(unprotect(&b).ok()?).ok()
    };
    open().unwrap_or_else(|| s.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comes_back_the_same_and_hides_what_it_says() {
        for plain in [&b""[..], b"482913", &[7; 300_000]] {
            let locked = lock(plain).unwrap();
            assert!(is_locked(&locked) && (plain.is_empty() || !locked.windows(plain.len()).any(|w| w == plain)));
            assert_eq!(unlock(locked).unwrap(), plain);
        }
    }
    #[test]
    fn damage_is_noticed() {
        let mut b = lock(b"secret").unwrap();
        *b.last_mut().unwrap() ^= 1;
        assert!(unlock(b).is_err());
        assert!(unlock(MARK.to_vec()).is_err());
    }
    #[test]
    fn what_was_never_locked_stays_readable() {
        assert_eq!(unlock(b"{\"items\":[]}".to_vec()).unwrap(), b"{\"items\":[]}");
    }
    #[test]
    fn text() {
        let url = "https://calendar.example/private-żółw/basic.ics";
        let locked = lock_text(url).unwrap();
        assert!(is_locked_text(&locked) && !locked.contains("private"));
        assert_eq!(lock_text(&locked).unwrap(), locked, "not twice");
        assert_eq!(unlock_text(&locked), url);
        for same in [url, "", "locked:", "locked:0", "locked:zz", "locked:€", "locked:00ff"] {
            assert_eq!(unlock_text(same), same);
        }
    }
}
