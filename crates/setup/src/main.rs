//! The installer. It carries the program, and before anything is changed it checks two sums (SHA-256): that of the
//! program inside, and its own against the one GitHub keeps for the release. Then the program installs itself, over an
//! older version if there is one. Settings are left alone, and an older version never replaces a newer one.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod pick;
use smooth_core::config::Island;
use smooth_core::i18n::{set_polish, tr};
use smooth_core::islands;
use smooth_core::release::{published, setup_file, Version, REPO};
use smooth_core::APP;
use smooth_platform::util::{data_dir, reg_text, sha256, system_look};
use smooth_platform::web;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows::core::HSTRING;
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::*;

const PROGRAM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/smooth.exe"));
const SUM: &str = env!("SMOOTH_SUM");
/// Where the program enters itself among the installed ones.
const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Smooth";
const HELP: &str = "Smooth Setup [option]
  (nothing)   check, ask, then install or update
  --quiet     the same without questions; stops if a sum is wrong
  --check     only check the sums
  --version";

/// What GitHub says about this file.
#[derive(Debug, PartialEq)]
enum Origin {
    Published,
    /// There is a file of this name, but not this one.
    Changed,
    /// No connection, or no such release.
    Unknown,
}
fn origin(own: &str, answer: Option<&str>) -> Origin {
    match answer.and_then(|a| published(a, Version::own(), &setup_file(Version::own()))) {
        Some(sum) if !own.is_empty() && sum == own => Origin::Published,
        Some(_) => Origin::Changed,
        None => Origin::Unknown,
    }
}
fn ask_github() -> Origin {
    let own = std::env::current_exe().and_then(std::fs::read).map(|b| sha256(&b)).unwrap_or_default();
    let answer = web::get(&format!("https://api.github.com/repos/{REPO}/releases/tags/{}", Version::own().tag()));
    origin(&own, answer.ok().as_deref())
}

/// Whether the program inside is the one that was packed.
fn whole(program: &[u8], sum: &str) -> bool {
    sum.len() == 64 && sha256(program) == sum
}

fn installed() -> Option<(Version, PathBuf)> {
    let read = |k| reg_text(HKEY_CURRENT_USER, ENTRY, k);
    let exe = PathBuf::from(read("InstallLocation")?).join("smooth.exe");
    Some((Version::parse(&read("DisplayVersion")?)?, exe)).filter(|i| i.1.is_file())
}
fn question(there: Option<Version>) -> Result<String, String> {
    let own = Version::own();
    match there {
        Some(v) if v > own => Err(tr("A newer version is already installed: {}").replace("{}", &v.to_string())),
        Some(v) if v == own => Ok(tr("Smooth {} is already installed. Install it again?").replace("{}", &own.to_string())),
        Some(v) => Ok(tr("Update Smooth from {a} to {b}?").replace("{a}", &v.to_string()).replace("{b}", &own.to_string())),
        None => Ok(tr("Install Smooth {}?").replace("{}", &own.to_string())),
    }
}

fn install(program: &[u8], chosen: Option<&[Island]>) -> Result<(), String> {
    // A folder of its own, which must not be there yet: nobody else has put anything into it.
    let dir = std::env::temp_dir().join(format!("smooth-setup-{}-{}", std::process::id(), smooth_platform::util::now()));
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let done = hand_on(&dir.join("smooth.exe"), program, chosen);
    let _ = std::fs::remove_dir_all(&dir);
    done?;
    let there = installed().and_then(|i| std::fs::read(i.1).ok());
    if there.is_some_and(|b| sha256(&b) == SUM) {
        Ok(())
    } else {
        Err(tr("What was installed is not what this installer carries").into())
    }
}
/// The program knows how to install itself, and says itself what went wrong.
fn hand_on(exe: &Path, program: &[u8], chosen: Option<&[Island]>) -> Result<(), String> {
    std::fs::write(exe, program).map_err(|e| e.to_string())?;
    // What it starts would otherwise hold on to the output of whoever started this.
    let mut run = Command::new(exe);
    run.arg("--install");
    if let Some(v) = chosen {
        run.args([islands::OPTION, &islands::to_word(v)]);
    }
    let ran = run.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    match ran {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err(tr("Smooth could not be installed").into()),
        Err(e) => Err(e.to_string()),
    }
}

/// `Ok(false)`: the user would rather not.
fn go(quiet: bool, check: bool) -> Result<bool, String> {
    if !whole(PROGRAM, SUM) {
        return Err(tr("This installer is damaged or was changed. Nothing was installed. Please download it again.").into());
    }
    let from = ask_github();
    if from == Origin::Changed {
        return Err(tr("This installer is not the one published on GitHub: its SHA-256 is different. Nothing was installed.").into());
    }
    if quiet || check {
        println!("program: SHA-256 {SUM}, as packed");
        println!("installer: {}", if from == Origin::Published { "SHA-256 as published on GitHub" } else { "not compared, GitHub has no answer" });
    }
    if check {
        return Ok(true);
    }
    let question = question(installed().map(|i| i.0))?;
    // Whoever has settings has chosen before.
    let new = !data_dir().join("config.toml").exists();
    let mut chosen = None;
    if !quiet {
        let sum = match from {
            Origin::Published => tr("Checked: its SHA-256 is the one published on GitHub."),
            _ => tr("Its SHA-256 could not be compared with the one on GitHub. Go on only if you trust where this file came from."),
        };
        let then = if new {
            tr("Next you choose the islands to start with. After that Smooth starts and takes the place of the Windows taskbar.")
        } else {
            tr("Smooth starts right after that and takes the place of the Windows taskbar. Your settings stay as they are.")
        };
        let kind = if from == Origin::Published { MB_ICONQUESTION } else { MB_ICONWARNING | MB_DEFBUTTON2 };
        if say(&format!("{question}\n\n{sum}\n\n{then}"), MB_YESNO | kind) != IDYES {
            return Ok(false);
        }
        if new {
            chosen = pick::pick().map_err(|e| e.message())?;
            if chosen.is_none() {
                return Ok(false);
            }
        }
    }
    install(PROGRAM, chosen.as_deref()).map(|_| true)
}
fn say(text: &str, kind: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(format!("{APP} {}", Version::own().tag())), kind | MB_SETFOREGROUND) }
}

fn main() {
    let first = std::env::args().nth(1).unwrap_or_default();
    if !first.is_empty() {
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    set_polish(system_look().polish);
    // For looking at the window alone. Nothing is installed.
    if cfg!(debug_assertions) && first == "--pick" {
        set_polish(std::env::args().nth(2).is_some_and(|l| l == "pl"));
        return println!("{:?}", pick::pick().map(|v| v.map(|v| islands::to_word(&v))));
    }
    let (quiet, check) = (first == "--quiet", first == "--check");
    match first.as_str() {
        "" | "--quiet" | "--check" => {}
        "--version" => return println!("{APP} Setup {}", Version::own()),
        _ => {
            println!("{HELP}");
            std::process::exit(if matches!(first.as_str(), "--help" | "-h" | "/?") { 0 } else { 2 });
        }
    }
    if let Err(e) = go(quiet, check) {
        if quiet || check {
            eprintln!("{e}");
        } else {
            say(&e, MB_OK | MB_ICONERROR);
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_program_that_was_packed() {
        let sum = sha256(b"program");
        assert!(whole(b"program", &sum));
        assert!(!whole(b"Program", &sum) && !whole(b"", "") && !whole(b"program", ""));
    }
    #[test]
    fn what_github_says() {
        let (v, sum) = (Version::own(), "a".repeat(64));
        let answer = format!(
            r#"{{"tag_name":"{t}","draft":false,"assets":[{{"name":"{f}","digest":"sha256:{sum}","browser_download_url":"https://github.com/{REPO}/releases/download/{t}/{f}"}}]}}"#,
            t = v.tag(),
            f = setup_file(v)
        );
        assert_eq!(origin(&sum, Some(&answer)), Origin::Published);
        assert_eq!(origin(&"b".repeat(64), Some(&answer)), Origin::Changed);
        assert_eq!(origin("", Some(&answer)), Origin::Changed, "a file that cannot be read is not trusted");
        assert_eq!((origin(&sum, None), origin(&sum, Some("{}"))), (Origin::Unknown, Origin::Unknown));
    }
    #[test]
    fn never_back_to_an_older_version() {
        let own = Version::own();
        assert!(question(None).is_ok() && question(Some(own)).is_ok() && question(Some(Version(0, 4, 1))).is_ok());
        assert!(question(Some(Version(own.0, own.1, own.2 + 1))).is_err());
    }
}
