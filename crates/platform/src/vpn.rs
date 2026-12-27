//! ExpressVPN, through the program for the command line that comes with it. That one tells every change by
//! itself, so nobody has to ask again and again.
use crate::util::thread;
use crate::Post;
use smooth_core::services::Vpn;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const CLIENT: &str = "expressvpn-client.exe";

fn folder() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(|p| PathBuf::from(p).join("ExpressVPN")).find(|p| p.join("expressvpnctl.exe").is_file())
}
fn ctl(args: &[&str]) -> Option<Command> {
    let mut c = Command::new(folder()?.join("expressvpnctl.exe"));
    c.args(args).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    Some(c)
}
/// Is its own window there, or at least its icon? Without it nothing can be switched.
pub fn running() -> bool {
    crate::privacy::is_running(CLIENT)
}

/// A child that ends with us, whatever becomes of us.
struct Leash(HANDLE);
unsafe impl Send for Leash {}
impl Leash {
    fn new(child: &std::process::Child) -> Result<Leash> {
        unsafe {
            let j = Leash(CreateJobObjectW(None, None)?);
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(j.0, JobObjectExtendedLimitInformation, &i as *const _ as _, size_of_val(&i) as u32)?;
            AssignProcessToJobObject(j.0, HANDLE(child.as_raw_handle()))?;
            Ok(j)
        }
    }
}
impl Drop for Leash {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Tells how the VPN is until it is dropped.
pub struct Watch {
    over: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Leash>>>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.over.store(true, SeqCst);
        self.child.lock().unwrap().take();
    }
}
pub fn watch(post: Post<(Vpn, String)>) -> Watch {
    let w = Watch { over: Default::default(), child: Default::default() };
    let (over, held) = (w.over.clone(), w.child.clone());
    thread("vpn", move || {
        while !over.load(SeqCst) {
            let Some(mut c) = ctl(&["monitor", "connectionstate"]) else {
                post((Vpn::Missing, String::new()));
                return;
            };
            if let Ok(mut child) = c.stdout(Stdio::piped()).spawn() {
                match Leash::new(&child) {
                    Ok(l) => *held.lock().unwrap() = Some(l),
                    Err(_) => drop(child.kill()),
                }
                // It may have been over in between.
                if over.load(SeqCst) {
                    held.lock().unwrap().take();
                }
                let out = child.stdout.take();
                for line in out.into_iter().flat_map(|o| BufReader::new(o).lines().map_while(|l| l.ok())) {
                    if let Some(s) = Vpn::parse(&line) {
                        post((s, region()));
                    }
                }
                held.lock().unwrap().take();
                let _ = child.wait();
            }
            if over.load(SeqCst) {
                return;
            }
            // Its service is not there, or is being updated.
            post((Vpn::Unknown, String::new()));
            std::thread::sleep(Duration::from_secs(5));
        }
    });
    w
}
fn region() -> String {
    run(&["get", "region"], 5).map(|r| smooth_core::services::region(&r)).unwrap_or_default()
}
/// What it answers, or why it does not.
fn run(args: &[&str], seconds: u64) -> std::result::Result<String, String> {
    let mut c = ctl(args).ok_or("ExpressVPN is missing")?;
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(seconds);
    // Its answers are short enough to wait in the pipe.
    let done = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            _ if Instant::now() > until => {
                let _ = (child.kill(), child.wait());
                return Err(String::new());
            }
            _ => std::thread::sleep(Duration::from_millis(40)),
        }
    };
    let read = |r: Option<&mut dyn Read>| {
        let mut s = String::new();
        r.map(|r| r.take(4096).read_to_string(&mut s));
        s.trim().to_string()
    };
    let out = read(child.stdout.as_mut().map(|x| x as _));
    if done.success() {
        return Ok(out);
    }
    let err = read(child.stderr.as_mut().map(|x| x as _));
    Err([err, out].into_iter().find(|s| !s.is_empty()).unwrap_or_default().lines().next().unwrap_or("").into())
}

/// Show its own window, or start it.
pub fn open() -> bool {
    folder().is_some_and(|d| Command::new(d.join(CLIENT)).current_dir(&d).spawn().is_ok())
}
/// Switch it on or off, and start it first if need be. Takes a while.
pub fn switch(on: bool) -> std::result::Result<(), String> {
    if !running() {
        if !open() {
            return Err(String::new());
        }
        let until = Instant::now() + Duration::from_secs(30);
        // It is there before it listens.
        while !running() || run(&["get", "connectionstate"], 5).is_err() {
            if Instant::now() > until {
                return Err(String::new());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    let what: &[&str] = if on { &["connect"] } else { &["disconnect"] };
    let mut last = run(what, 60);
    // One that has just been started may need a moment more.
    if last.is_err() {
        std::thread::sleep(Duration::from_secs(3));
        last = run(what, 60);
    }
    last.map(|_| ()).inspect_err(|_| crate::log::warn("ExpressVPN did not do what it was asked to"))
}
