//! Docker, through the pipe its engine listens on. It tells by itself when a container changes, so nobody has to
//! ask again and again, and an engine that rests is left to rest.
use crate::util::thread;
use crate::Post;
use smooth_core::docker::*;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_PIPE_BUSY, HANDLE};
use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use windows::Win32::System::IO::CancelIoEx;

const PIPE: &str = r"\\.\pipe\docker_engine";
/// No answer is longer than this.
const MOST: u64 = 16 << 20;

fn program() -> Option<PathBuf> {
    [("ProgramFiles", r"Docker\Docker"), ("LOCALAPPDATA", r"Programs\DockerDesktop")]
        .iter()
        .filter_map(|(v, p)| Some(PathBuf::from(std::env::var_os(v)?).join(p).join("Docker Desktop.exe")))
        .find(|p| p.is_file())
}
/// Start Docker Desktop, or show its window.
pub fn open() -> bool {
    program().is_some_and(|p| Command::new(p).spawn().is_ok())
}

fn connect() -> std::io::Result<File> {
    let mut tries = 0;
    loop {
        // Whoever is on the other side may see who we are, but not act in our name.
        match File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(PIPE) {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            r => return r,
        }
    }
}
fn cancel(f: &File) {
    unsafe {
        let _ = CancelIoEx(HANDLE(f.as_raw_handle()), None);
    }
}
fn ask(what: &str, seconds: u64) -> std::io::Result<(u16, String)> {
    let f = Arc::new(connect()?);
    let (done, wait) = channel::<()>();
    let g = f.clone();
    thread("docker clock", move || {
        let mut left = Duration::from_secs(seconds);
        // More than once: it may be between two reads.
        while wait.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
            cancel(&g);
            left = Duration::from_millis(100);
        }
    });
    let mut b = vec![];
    let r = (&*f).write_all(what.as_bytes()).and_then(|_| (&*f).take(MOST).read_to_end(&mut b));
    drop(done);
    // Some close the pipe with an error once all is said.
    answer(&b).ok_or_else(|| r.err().unwrap_or(ErrorKind::InvalidData.into()))
}

pub fn look() -> Engine {
    match ask(&request("GET", LIST), 10) {
        Ok((200, b)) => containers(&b).map_or(Engine::Silent, Engine::Ready),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if program().is_some() {
                Engine::Asleep
            } else {
                Engine::Missing
            }
        }
        _ => Engine::Silent,
    }
}
/// Carry this out. Takes as long as the container needs. `sure`: even if it is deleted by that.
pub fn carry_out(id: &str, o: Order, sure: bool) -> Result<(), No> {
    let said = |e: std::io::Error| {
        crate::log::warn(format!("Docker did not answer: {e}"));
        No::Said(String::new())
    };
    let nothing = || No::Said(String::new());
    if o == Order::Stop && !sure {
        let (status, body) = ask(&inspect(id).ok_or_else(nothing)?, 10).map_err(said)?;
        if status == 200 && vanishes(&body) != Some(false) {
            return Err(No::Vanishes);
        }
    }
    match ask(&order(id, o).ok_or_else(nothing)?, 120).map_err(said)? {
        // 304: it was so already.
        (200..=299 | 304, _) => Ok(()),
        (n, body) => {
            crate::log::warn(format!("Docker refused an order: {n}"));
            Err(No::Said(complaint(&body)))
        }
    }
}

/// Tells how the containers are until it is dropped.
pub struct Watch {
    over: Arc<AtomicBool>,
    line: Arc<Mutex<Weak<File>>>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.over.store(true, SeqCst);
        let line = self.line.lock().unwrap().clone();
        thread("docker end", move || {
            while let Some(f) = line.upgrade() {
                cancel(&f);
                drop(f);
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }
}
pub fn watch(post: Post<Engine>) -> Watch {
    let w = Watch { over: Default::default(), line: Default::default() };
    let (over, line) = (w.over.clone(), w.line.clone());
    thread("docker", move || {
        while !over.load(SeqCst) {
            let now = look();
            let ready = matches!(now, Engine::Ready(_));
            post(now);
            if ready {
                if let Ok(f) = connect().map(Arc::new) {
                    *line.lock().unwrap() = Arc::downgrade(&f);
                    listen(&f, &over, &post);
                }
            }
            // It is not there, or has just gone.
            for _ in 0..15 {
                if over.load(SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    });
    w
}
fn listen(f: &File, over: &AtomicBool, post: &Post<Engine>) {
    let mut f = f;
    if over.load(SeqCst) || f.write_all(request("GET", EVENTS).as_bytes()).is_err() {
        return;
    }
    let mut b = vec![0; 1 << 16];
    // The first to come is the head of the answer. From then on nothing is missed.
    while !over.load(SeqCst) && matches!(f.read(&mut b), Ok(1..)) {
        // Changes come in swarms.
        std::thread::sleep(Duration::from_millis(250));
        if !over.load(SeqCst) {
            post(look());
        }
    }
}
