//! What went wrong, written down so that it can be mended: a log of errors, and a report for every crash.
//!
//! These files are made to be shown to somebody else. So they say what happened and never with what: no
//! copied text, no codes, no names of files, networks or people, no addresses beyond the host, no keys.
use crate::util;
use smooth_core::date;
use std::backtrace::Backtrace;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fmt::{Debug, Write as _};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::LibraryLoader::*;

/// A log of this size makes room for a new one; the one before is kept.
const LARGEST: u64 = 512 << 10;
/// How many reports of crashes are kept.
const REPORTS: usize = 10;
/// How many of the last steps a report tells.
const STEPS: usize = 40;
/// The same line is not written again for this long, only counted.
const AGAIN: Duration = Duration::from_secs(600);

struct About {
    version: String,
    mode: String,
    since: Instant,
}
/// Nothing is written before `begin`, so tests leave no traces.
static ABOUT: OnceLock<About> = OnceLock::new();
static LAST: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
/// Lines that were written, when, and how often they came again since.
static SAID: Mutex<Vec<(String, Instant, u32)>> = Mutex::new(vec![]);
static FALLING: AtomicBool = AtomicBool::new(false);

pub fn dir() -> PathBuf {
    util::data_dir().join("logs")
}
fn now() -> String {
    date::stamp(util::local_now())
}

/// Start to write, and see to it that no crash goes by without a report.
pub fn begin(version: String, mode: &str) {
    if ABOUT.set(About { version, mode: mode.into(), since: Instant::now() }).is_err() {
        return;
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let at = p.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
        let said = p.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        crashed(&format!("panic at {at}: {}", discreet(&said)));
        before(p);
    }));
    unsafe { SetUnhandledExceptionFilter(Some(fallen)) };
}

pub fn info(text: impl AsRef<str>) {
    line("info ", text.as_ref());
}
/// Something did not work, and the program found a way around it.
pub fn warn(text: impl AsRef<str>) {
    line("warn ", text.as_ref());
}
pub fn error(text: impl AsRef<str>) {
    line("ERROR", text.as_ref());
}
/// Note the error of something that has no better way to deal with it.
pub fn check<T, E: std::fmt::Display>(what: &str, r: Result<T, E>) -> Option<T> {
    r.inspect_err(|e| error(format!("{what}: {e}"))).ok()
}

fn line(level: &str, text: &str) {
    if ABOUT.get().is_none() {
        return;
    }
    let text = one_line(text);
    let Some(more) = SAID.lock().ok().and_then(|mut s| news(&mut s, &text, Instant::now())) else { return };
    let more = if more > 0 { format!(" ({more} more times since the last one)") } else { String::new() };
    put(&dir(), &format!("{} [{}] {level} {text}{more}", now(), std::process::id()));
}
/// Whether a line is worth writing, and how often it was left out before.
fn news(said: &mut Vec<(String, Instant, u32)>, text: &str, at: Instant) -> Option<u32> {
    if let Some(s) = said.iter_mut().find(|s| s.0 == text) {
        if at.saturating_duration_since(s.1) < AGAIN {
            s.2 += 1;
            return None;
        }
        s.1 = at;
        return Some(std::mem::take(&mut s.2));
    }
    if said.len() >= 64 {
        said.remove(0);
    }
    said.push((text.into(), at, 0));
    Some(0)
}
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(1000).collect()
}
fn put(dir: &Path, line: &str) {
    let _ = std::fs::create_dir_all(dir);
    let file = dir.join("smooth.log");
    if file.metadata().is_ok_and(|m| m.len() > LARGEST) {
        let _ = std::fs::rename(&file, dir.join("smooth.old.log"));
    }
    // Opened for each line: the guard writes here too, and nothing is lost if this program ends now.
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(file) {
        let _ = f.write_all(format!("{line}\r\n").as_bytes());
    }
}

/// Remember what the program was doing. It is written down only if it crashes.
pub fn step(what: impl Into<String>) {
    if let Ok(mut l) = LAST.try_lock() {
        if l.len() >= STEPS {
            l.pop_front();
        }
        l.push_back(format!("{} {}", now(), what.into()));
    }
}
pub fn last_step() -> String {
    LAST.try_lock().ok().and_then(|l| l.back().cloned()).unwrap_or_default()
}
/// The name of a value without what is in it: `Widget(Cpu)` → `Widget`.
pub fn name(v: &impl Debug) -> String {
    struct Head(String);
    impl std::fmt::Write for Head {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            for c in s.chars() {
                if !c.is_ascii_alphanumeric() {
                    return Err(std::fmt::Error);
                }
                self.0.push(c);
            }
            Ok(())
        }
    }
    let mut h = Head(String::new());
    let _ = write!(h, "{v:?}");
    h.0
}

/// Rust quotes the text it stumbled over, and that may be anything. What went wrong is enough.
fn discreet(said: &str) -> String {
    let said = match [" of `", "; it is inside"].iter().filter_map(|s| said.find(s)).min() {
        Some(i) => format!("{} (text left out)", &said[..i]),
        None => said.into(),
    };
    one_line(&said)
}

/// Write a report of what has just happened on this thread.
fn crashed(what: &str) {
    let Some(about) = ABOUT.get() else { return };
    error(what);
    let mut r = format!("Smooth {}\r\nWindows {}\r\nMode {}\r\nTime {}, {} s after the start\r\n", about.version, windows(), about.mode, now(), about.since.elapsed().as_secs());
    let _ = write!(r, "Thread {}\r\n\r\n{what}\r\n\r\nLast steps, the newest at the end:\r\n", std::thread::current().name().unwrap_or("without a name"));
    if let Ok(l) = LAST.try_lock() {
        l.iter().for_each(|s| r += &format!("  {s}\r\n"));
    }
    r += "\r\nPlaces in the program, for a copy without its smooth.pdb:\r\n";
    let mut at = [std::ptr::null_mut(); 48];
    let n = unsafe { RtlCaptureStackBackTrace(0, &mut at, None) } as usize;
    at[..n].iter().for_each(|a| r += &format!("  {}\r\n", place(*a)));
    let path = report(&dir(), &r);
    // Finding the names is the most that is asked of a program in trouble. The rest is safe by now.
    let mut trace = format!("\r\n{}", Backtrace::force_capture());
    // The folder of whoever built it has their name in it.
    if let Some(home) = std::env::var("USERPROFILE").ok().filter(|h| !h.is_empty()) {
        trace = trace.replace(&home, "~").replace(&home.replace('\\', "/"), "~");
    }
    if let Some(mut f) = path.and_then(|p| std::fs::OpenOptions::new().append(true).open(p).ok()) {
        let _ = f.write_all(trace.as_bytes());
    }
}
fn report(dir: &Path, text: &str) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(dir);
    let mut old: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("crash "))).collect();
    // The names begin with the time.
    old.sort();
    for p in old.iter().rev().skip(REPORTS - 1) {
        let _ = std::fs::remove_file(p);
    }
    let path = (0..100).map(|i| dir.join(format!("crash {}-{i:02}.txt", now()))).find(|p| !p.exists())?;
    std::fs::write(&path, text).ok()?;
    Some(path)
}

/// `smooth.exe+0x1234`: where an address is, whatever place the file was loaded at.
fn place(at: *const c_void) -> String {
    unsafe {
        let mut m = HMODULE::default();
        let how = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(how, PCWSTR(at as _), &mut m).is_err() {
            return format!("{at:p}");
        }
        let mut b = [0u16; 512];
        GetModuleFileNameW(Some(m), &mut b);
        // Only the name: the folder may have the user's in it.
        let file = util::text(&b).rsplit('\\').next().unwrap_or("").to_string();
        format!("{file}+{:#x}", at as usize - m.0 as usize)
    }
}
fn windows() -> String {
    let get = |n| util::reg_text(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", n).unwrap_or_default();
    format!("{} build {}", get("DisplayVersion"), get("CurrentBuildNumber"))
}
/// What the log says first about a copy that has just been started.
pub fn started() {
    if let Some(a) = ABOUT.get() {
        info(format!("started: Smooth {}, Windows {}, mode {}", a.version, windows(), a.mode));
    }
}

/// The last thing Windows calls in a program that has touched memory it should not, or the like.
unsafe extern "system" fn fallen(p: *const EXCEPTION_POINTERS) -> i32 {
    // Not again, if writing this down fails too.
    if !FALLING.swap(true, SeqCst) {
        unsafe {
            if let Some(r) = p.as_ref().and_then(|p| p.ExceptionRecord.as_ref()) {
                crashed(&format!("{} at {}", code(r.ExceptionCode.0 as u32), place(r.ExceptionAddress)));
            }
        }
    }
    // Windows goes on as if we had not been asked, and the guard sees how it ended.
    0
}
/// How a program ended, in words.
pub fn code(c: u32) -> String {
    let what = match c {
        0xC000_0005 => "access violation",
        0xC000_00FD => "stack overflow",
        0xC000_0374 => "damaged heap",
        0xC000_0409 => "ended by itself at once (abort)",
        0xC000_001D => "illegal instruction",
        0xC000_0094 => "division by zero",
        0xC000_027B => "error inside of Windows' own interface parts",
        0xE06D_7363 => "C++ exception",
        101 => "panic",
        1 => "ended from outside or with an error",
        _ => "code",
    };
    format!("{what} ({c:#x})")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("smooth-log-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn a_full_log_makes_room() {
        let d = temp("full");
        std::fs::write(d.join("smooth.log"), vec![b'x'; LARGEST as usize + 1]).unwrap();
        put(&d, "new");
        assert_eq!(std::fs::read_to_string(d.join("smooth.log")).unwrap(), "new\r\n");
        assert!(d.join("smooth.old.log").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_the_newest_reports_stay() {
        let d = temp("reports");
        for i in 0..REPORTS + 3 {
            std::fs::write(d.join(format!("crash 2020-01-{:02} 000000-00.txt", i + 1)), "").unwrap();
        }
        let new = report(&d, "what").unwrap();
        assert_eq!(std::fs::read_to_string(new).unwrap(), "what");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), REPORTS);
        assert!(!d.join("crash 2020-01-01 000000-00.txt").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn the_same_again_is_only_counted() {
        let (mut s, t) = (vec![], Instant::now());
        assert_eq!(news(&mut s, "a", t), Some(0));
        assert_eq!((news(&mut s, "a", t), news(&mut s, "a", t), news(&mut s, "b", t)), (None, None, Some(0)));
        assert_eq!(news(&mut s, "a", t + AGAIN), Some(2));
    }
    #[test]
    fn no_secrets() {
        // As Rust itself words it.
        for f in [|| drop("żółw-482913"[1..].to_string()), || drop("482913"[..std::hint::black_box(99)].to_string())] {
            let e = std::panic::catch_unwind(f).unwrap_err();
            let said = e.downcast_ref::<String>().cloned().unwrap_or_default();
            assert!(said.contains("byte index") && !discreet(&said).contains("482913"), "{said}");
        }
        // Older versions of Rust quote all of the text, newer ones the letter.
        for said in [
            "byte index 1 is not a char boundary; it is inside 'ż' (bytes 0..2) of `żółw-482913`",
            "start byte index 1 is not a char boundary; it is inside 'ż' (bytes 0..2 of string)",
            "byte index 99 is out of bounds of `482913`",
        ] {
            let told = discreet(said);
            assert!(told.starts_with(&said[..10]) && !told.contains("482913") && !told.contains('ż'), "{told}");
        }
        assert_eq!(discreet("called `Option::unwrap()` on a `None` value"), "called `Option::unwrap()` on a `None` value");
        #[derive(Debug)]
        #[allow(dead_code)]
        enum E {
            Copy(String),
        }
        assert_eq!(name(&E::Copy("482913".into())), "Copy");
    }
    #[test]
    fn places_are_told_by_file() {
        let p = place(places_are_told_by_file as *const c_void);
        assert!(p.contains(".exe+0x"), "{p}");
    }
}
