//! Which programs are using the microphone or the camera right now.
use crate::Post;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct InUse {
    /// Program paths or app ids.
    pub microphone: Vec<String>,
    pub camera: Vec<String>,
}
const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

fn children(path: &str) -> Vec<String> {
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut k).is_err() {
            return vec![];
        }
        let mut out = vec![];
        for i in 0.. {
            let (mut b, mut n) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(k, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(k);
        out
    }
}
/// A program that is running now.
struct Running {
    /// The name of its file, in small letters.
    file: String,
    /// The family of its package, if it has one.
    family: String,
    /// When it was started, in the time of Windows; `None` if it does not let us see.
    since: Option<u64>,
}
fn running() -> Vec<Running> {
    let mut out = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let mut r = Running { file: crate::util::text(&e.szExeFile).to_lowercase(), family: String::new(), since: None };
            if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                let (mut born, mut a, mut b, mut c) = Default::default();
                if GetProcessTimes(p, &mut born, &mut a, &mut b, &mut c).is_ok() {
                    r.since = Some((born.dwHighDateTime as u64) << 32 | born.dwLowDateTime as u64);
                }
                let (mut b, mut n) = ([0u16; 256], 256u32);
                if GetPackageFamilyName(p, &mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS {
                    r.family = crate::util::text(&b);
                }
                let _ = CloseHandle(p);
            }
            out.push(r);
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}
/// Is there a program with this file name?
pub fn is_running(file: &str) -> bool {
    running().iter().any(|r| r.file.eq_ignore_ascii_case(file))
}
/// Windows notes when a program begins and when it stops. One that crashes or is ended never stops, and would
/// be listening for years. So it has to be there still, and to have been there when it began: started
/// again since, it has not asked for anything yet. In doubt it counts.
fn believable(entry: &str, packaged: bool, began: u64, running: &[Running]) -> bool {
    let entry = entry.to_lowercase();
    running.iter().any(|r| {
        // The entry is the path with `#` for each `\`.
        let same = if packaged { r.family.eq_ignore_ascii_case(&entry) } else { entry.strip_suffix(r.file.as_str()).is_some_and(|d| d.is_empty() || d.ends_with('#')) };
        same && r.since.is_none_or(|s| s <= began)
    })
}

fn using(what: &str) -> Vec<String> {
    let base = format!("{STORE}\\{what}");
    let began = |p: &str| {
        let q = |n: &str| crate::util::reg_bytes(HKEY_CURRENT_USER, p, n).filter(|b| b.len() == 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
        q("LastUsedTimeStart").filter(|v| *v > 0 && q("LastUsedTimeStop") == Some(0))
    };
    let desktop = format!("{base}\\NonPackaged");
    let list = |dir: &str, packaged| children(dir).into_iter().filter(|c| c != "NonPackaged").filter_map(|c| Some((began(&format!("{dir}\\{c}"))?, c, packaged))).collect::<Vec<_>>();
    let mut open = list(&base, true);
    open.extend(list(&desktop, false));
    if open.is_empty() {
        return vec![];
    }
    let now = running();
    open.retain(|(began, entry, packaged)| believable(entry, *packaged, *began, &now));
    let mut out: Vec<String> = open.into_iter().map(|(_, c, packaged)| if packaged { c } else { c.replace('#', "\\") }).collect();
    // Windows' own parts are not worth an alert.
    out.retain(|p| !p.to_lowercase().contains("\\windows\\system32\\"));
    out
}

/// How often to see who listens, in milliseconds. Neither its beginning nor its end has to change anything in the
/// registry.
const STILL: u32 = 3000;

/// Reports now and on every change.
pub fn watch(post: Post<InUse>) {
    crate::util::thread("privacy", move || unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(STORE), None, KEY_NOTIFY | KEY_READ, &mut k).is_err() {
            return;
        }
        let Ok(e) = CreateEventW(None, false, false, None) else { return };
        let mut last = InUse::default();
        let mut asked = false;
        loop {
            // One request is good for one change.
            if !asked && RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_err() {
                return;
            }
            asked = true;
            let mut now = InUse { microphone: using("microphone"), camera: using("webcam") };
            // Newer versions of Windows write down neither. For the microphone there is another way to know.
            for p in crate::audio::listeners() {
                if !now.microphone.iter().any(|m| m.eq_ignore_ascii_case(&p)) {
                    now.microphone.push(p);
                }
            }
            if now != last {
                last = now.clone();
                post(now);
            }
            match WaitForSingleObject(e, STILL) {
                WAIT_OBJECT_0 => asked = false,
                WAIT_TIMEOUT => {}
                _ => return,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_is_gone_does_not_listen() {
        let run = |file: &str, family: &str, since| Running { file: file.into(), family: family.into(), since };
        let discord = "C:#Users#a#AppData#Local#Discord#app-1.0.9195#Discord.exe";
        let hears = |running: &[Running]| believable(discord, false, 100, running);
        assert!(!hears(&[]) && !hears(&[run("mail.exe", "", Some(1))]), "it is not running");
        assert!(!hears(&[run("discord.exe", "", Some(101))]), "started again later");
        assert!(!hears(&[run("cord.exe", "", Some(1))]), "another name with the same end");
        assert!(hears(&[run("discord.exe", "", Some(300)), run("discord.exe", "", Some(50))]), "one of its processes was there");
        assert!(hears(&[run("discord.exe", "", None)]), "in doubt it counts");
        let camera = |running: &[Running]| believable("Microsoft.WindowsCamera_8wekyb3d8bbwe", true, 100, running);
        assert!(camera(&[run("windowscamera.exe", "Microsoft.WindowsCamera_8wekyb3d8bbwe", Some(9))]));
        assert!(!camera(&[run("windowscamera.exe", "", Some(9))]) && !camera(&[]));
    }
    #[test]
    fn this_test_is_running() {
        let own = std::env::current_exe().unwrap().to_string_lossy().replace('\\', "#");
        assert!(believable(&own, false, u64::MAX, &running()) && !believable(&own, false, 1, &running()));
    }
}
