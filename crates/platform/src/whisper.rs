//! Whisper, which hears far better than the recogniser of Windows. It is a program and a model of whisper.cpp, fetched
//! once when the user asks for it and run on this computer; no recording leaves it.
use crate::{log, util, voice, web};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

/// Something to fetch. Only exactly this is taken: a file that was changed since is not.
struct Part {
    url: &'static str,
    size: usize,
    sum: &'static str,
}
const TOOL: Part =
    Part { url: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip", size: 9_168_428, sum: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b" };
const ENGLISH: Part = Part {
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.en-q5_1.bin",
    size: 190_098_681,
    sum: "bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30",
};
const OTHERS: Part = Part {
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
    size: 190_085_487,
    sum: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
};
const PROGRAM: &str = "whisper-cli.exe";
const MODEL: &str = "model.bin";
/// The recording that is being listened to. The program stumbles over unusual letters in paths, so it only ever sees
/// plain names in its own folder.
const NOW: &str = "now.wav";
/// One recording at a time: each takes most of the processor.
static AT_WORK: Mutex<()> = Mutex::new(());

fn home() -> PathBuf {
    util::data_dir().join("whisper")
}
pub fn ready() -> bool {
    [PROGRAM, MODEL].iter().all(|f| home().join(f).is_file())
}
/// The language of the user, as in `en`.
fn language() -> String {
    let mut b = [0u16; 85];
    unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut b) };
    util::text(&b).split('-').next().unwrap_or("").to_lowercase()
}
fn get(p: &Part, mut so_far: impl FnMut(usize)) -> Result<Vec<u8>, String> {
    let b = web::fetch(p.url, p.size + 1, &mut so_far).map_err(|e| e.message())?;
    if b.len() != p.size || util::sha256(&b) != p.sum {
        return Err("not what was published".into());
    }
    Ok(b)
}
fn quiet(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0);
    c
}
/// Fetch it, check it, and see that it starts here. `so_far` hears how much is done, 0–1. Takes minutes.
pub fn install(so_far: impl Fn(f32)) -> Result<(), String> {
    let model = if language() == "en" { ENGLISH } else { OTHERS };
    let all = (TOOL.size + model.size) as f32;
    let new = util::data_dir().join("whisper.new");
    let wrong = |e: std::io::Error| e.to_string();
    let work = || {
        let _ = std::fs::remove_dir_all(&new);
        std::fs::create_dir_all(&new).map_err(wrong)?;
        std::fs::write(new.join("tool.zip"), get(&TOOL, |n| so_far(n as f32 / all))?).map_err(wrong)?;
        std::fs::write(new.join(MODEL), get(&model, |n| so_far((TOOL.size + n) as f32 / all))?).map_err(wrong)?;
        // Windows brings a program that opens archives. Only what is needed comes out.
        let tar = quiet(&util::system_dir().join("tar.exe"))
            .current_dir(&new)
            .args(["-xf", "tool.zip", "--strip-components", "1"])
            .args(["whisper-cli.exe", "whisper.dll", "ggml*.dll"].map(|f| format!("Release/{f}")))
            .status();
        if !tar.map_err(wrong)?.success() {
            return Err("the archive cannot be opened".into());
        }
        std::fs::remove_file(new.join("tool.zip")).map_err(wrong)?;
        if !quiet(&new.join(PROGRAM)).current_dir(&new).arg("--help").status().map_err(wrong)?.success() {
            return Err("it does not start on this computer".into());
        }
        let _one = AT_WORK.lock();
        let _ = std::fs::remove_dir_all(home());
        std::fs::rename(&new, home()).map_err(wrong)
    };
    work().inspect_err(|e| {
        log::error(format!("Whisper was not installed: {e}"));
        let _ = std::fs::remove_dir_all(&new);
    })
}
pub fn remove() {
    let _one = AT_WORK.lock();
    if let Err(e) = std::fs::remove_dir_all(home()) {
        log::warn(format!("Whisper was not removed: {:?}", e.kind()));
    }
}
/// Throw away a copy of a recording that was left behind when the computer went off.
pub fn tidy() {
    if let Ok(_free) = AT_WORK.try_lock() {
        let _ = std::fs::remove_file(home().join(NOW));
    }
}

/// What is said in a recording. Takes about a third of its length, so not on the thread of the interface.
pub fn transcribe(path: &Path) -> Result<String, String> {
    // In silence it hears words that nobody said.
    if !voice::anything(path) {
        return Ok(String::new());
    }
    let _one = AT_WORK.lock();
    let (dir, copy) = (home(), home().join(NOW));
    let wrong = |e: std::io::Error| e.to_string();
    std::fs::copy(path, &copy).map_err(wrong)?;
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() * 3 / 4).clamp(1, 8));
    let mut c = quiet(&dir.join(PROGRAM));
    c.current_dir(&dir).args(["-m", MODEL, "-f", NOW, "-nt", "-np", "-sns", "-t", &threads.to_string()]);
    let of = language();
    if of != "en" {
        c.args(["-l", &of]);
    }
    let mut run = || {
        let mut p = c.stdout(Stdio::piped()).spawn().map_err(wrong)?;
        let mut out = p.stdout.take().ok_or("no output")?;
        // Read all along, or it would wait for us with a full pipe.
        let text = std::thread::spawn(move || {
            let mut b = vec![];
            out.read_to_end(&mut b).map(|_| b)
        });
        let limit = Instant::now() + Duration::from_secs(300 + voice::length(path).max(0) as u64 * 6);
        let end = loop {
            if let Some(s) = p.try_wait().map_err(wrong)? {
                break s;
            }
            if Instant::now() > limit {
                let _ = p.kill();
                let _ = p.wait();
                return Err("it took too long".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let text = text.join().map_err(|_| "no output")?.map_err(wrong)?;
        if end.success() {
            Ok(clean(&String::from_utf8_lossy(&text)))
        } else {
            Err(format!("it ended with {end}"))
        }
    };
    let said = run();
    let _ = std::fs::remove_file(&copy);
    said
}
/// Without remarks such as `[BLANK_AUDIO]` or `(music)`, in one piece.
fn clean(s: &str) -> String {
    let remark = |l: &&str| (l.starts_with('[') && l.ends_with(']')) || (l.starts_with('(') && l.ends_with(')'));
    s.lines().map(str::trim).filter(|l| !l.is_empty() && !remark(l)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_words_are_left() {
        assert_eq!(clean("\r\n Today was fine.\n [BLANK_AUDIO]\n (birds)\n I walked (a lot).\n"), "Today was fine. I walked (a lot).");
        assert_eq!(clean(" [MUSIC]\n"), "");
    }
    #[test]
    fn what_is_fetched_is_pinned() {
        for p in [TOOL, ENGLISH, OTHERS] {
            assert!(p.url.starts_with("https://") && p.sum.len() == 64 && p.sum.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }
}
