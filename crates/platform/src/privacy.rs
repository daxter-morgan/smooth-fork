//! Which programs are using the microphone or the camera right now, and turning cameras off.
use crate::Post;
use windows::core::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_InstanceId;
use windows::Win32::Foundation::*;
use windows::Win32::Media::KernelStreaming::KSCATEGORY_VIDEO_CAMERA;
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct InUse {
    /// Program paths or app ids.
    pub microphone: Vec<String>,
    pub camera: Vec<String>,
}
/// The cameras of this PC, taken together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Camera {
    #[default]
    None,
    On,
    /// Every one is switched off, so no program can have it.
    Off,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switched {
    Done,
    /// The user did not give Windows permission.
    Refused,
    /// A program holds on to it, or Windows wants a restart.
    Held,
}
/// Cameras that work or were switched off, by their id, and whether they are off. One that is unplugged or broken is left out.
fn cameras() -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = vec![];
    unsafe {
        let mut n = 0;
        // A camera that is off has no live interface, so all of them are looked at.
        let all = CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &KSCATEGORY_VIDEO_CAMERA, None, all) != CR_SUCCESS {
            return out;
        }
        let mut list = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&KSCATEGORY_VIDEO_CAMERA, None, &mut list, all) != CR_SUCCESS {
            return out;
        }
        for face in list.split(|c| *c == 0).filter(|f| !f.is_empty()) {
            let face = HSTRING::from_wide(face);
            let (mut kind, mut id, mut size) = (Default::default(), [0u16; 256], 512u32);
            if CM_Get_Device_Interface_PropertyW(&face, &DEVPKEY_Device_InstanceId, &mut kind, Some(id.as_mut_ptr().cast()), &mut size, 0) != CR_SUCCESS {
                continue;
            }
            let (mut node, mut status, mut problem) = (0, Default::default(), Default::default());
            if CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS || CM_Get_DevNode_Status(&mut status, &mut problem, node, 0) != CR_SUCCESS {
                continue;
            }
            let (id, off) = (crate::util::text(&id), problem == CM_PROB_DISABLED);
            if (off || status.contains(DN_STARTED)) && !out.iter().any(|c| c.0 == id) {
                out.push((id, off));
            }
        }
    }
    out
}
pub fn camera() -> Camera {
    match cameras().as_slice() {
        [] => Camera::None,
        all if all.iter().all(|c| c.1) => Camera::Off,
        _ => Camera::On,
    }
}
/// Safe to stand between quotes on a command line.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || r"\&_{}.#-".contains(c))
}
/// Turn every camera on or off. The privacy switches of Windows would need no permission, but newer versions take no
/// notice when another program sets them, and desktop programs go on filming. A device that is off is off for all.
/// Waits for the user, who is asked by Windows.
pub fn switch_camera(on: bool) -> Switched {
    if on {
        unlock();
    }
    // Its own tool, from its own folder: nothing else is given these rights.
    let tool = crate::util::system_dir().join("pnputil.exe");
    for (id, _) in cameras().iter().filter(|c| c.1 == on && plain(&c.0)) {
        match elevated(&tool.to_string_lossy(), &format!("/{}-device \"{id}\"", if on { "enable" } else { "disable" })) {
            Ok(0) => {}
            Ok(code) => crate::log::warn(format!("a camera could not be switched: {code}")),
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Switched::Refused,
            Err(e) => {
                crate::log::warn(format!("a camera could not be switched: {e}"));
                return Switched::Held;
            }
        }
    }
    if camera() == if on { Camera::On } else { Camera::Off } {
        Switched::Done
    } else {
        Switched::Held
    }
}
/// Run a program as administrator, unseen, and wait for what it says.
fn elevated(file: &str, args: &str) -> Result<u32> {
    let (file, args) = (HSTRING::from(file), HSTRING::from(args));
    let mut s = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut s)?;
        let mut code = WAIT_TIMEOUT.0;
        if WaitForSingleObject(s.hProcess, 30_000) == WAIT_OBJECT_0 {
            GetExitCodeProcess(s.hProcess, &mut code)?;
        }
        let _ = CloseHandle(s.hProcess);
        Ok(code)
    }
}
/// The camera switches under Privacy in the settings of Windows may stand in the way of one that is on.
fn unlock() {
    for k in [format!(r"{STORE}\webcam"), format!(r"{STORE}\webcam\NonPackaged")] {
        if crate::util::reg_text(HKEY_CURRENT_USER, &k, "Value").is_some_and(|v| v == "Deny") {
            let _ = crate::util::reg_set_text(HKEY_CURRENT_USER, &k, "Value", "Allow");
        }
    }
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

/// How often to see whether a program that listens is still there, in milliseconds. Its end changes nothing
/// in the registry if it was not a proper one.
const STILL: u32 = 3000;

/// Reports now and on every change; sleeps in between.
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
            let now = InUse { microphone: using("microphone"), camera: using("webcam") };
            if now != last {
                last = now.clone();
                post(now);
            }
            match WaitForSingleObject(e, if last.microphone.is_empty() && last.camera.is_empty() { INFINITE } else { STILL }) {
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
    fn only_ids_reach_the_command_line() {
        assert!(plain(r"USB\VID_2E1A&PID_4C04&MI_00\8&32BE47E1&0&0000"));
        assert!(plain(r"SWD\VCAMDEVAPI\{0.0-1}#A"));
        for bad in ["", "a b", "a\" /force", "%PATH%", "a|b"] {
            assert!(!plain(bad), "{bad}");
        }
    }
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
