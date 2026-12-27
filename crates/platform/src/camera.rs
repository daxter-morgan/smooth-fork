//! Turning the cameras of this PC off and on.
//!
//! The privacy switches of Windows would need no permission, but newer versions take no notice when another program sets
//! them. A device that is off is off for everybody. Windows does not switch one off while a program holds on to it, and some
//! helpers of webcams never let go; they are ended first. That takes the rights of an administrator, so this program starts
//! itself once more with them, does this one thing and ends. Windows asks the first time; after that `errand` does it.
use crate::{errand, log, util};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_InstanceId;
use windows::Win32::Foundation::*;
use windows::Win32::Media::KernelStreaming::KSCATEGORY_VIDEO_CAMERA;
use windows::Win32::System::EventLog::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// The cameras of this PC, taken together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Camera {
    #[default]
    None,
    On,
    /// Every one is switched off, so no program can have it.
    Off,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Switched {
    Done,
    /// The user did not give Windows permission.
    Refused,
    /// It stays as it was. The program that holds on to it, if that is known.
    Held(String),
}
/// The option this program starts itself with.
pub const OPTION: &str = "--camera";
/// The name of the task in the scheduler of Windows.
const TASK: &str = "Smooth camera";
/// Between the parts of a request. No id has it.
const BAR: char = '|';
/// What the helper ends with; any other number is one more than the id of a program that is in the way.
const DONE: u32 = 0;
const FAILED: u32 = 2;

struct One {
    id: String,
    node: u32,
    off: bool,
}
/// Those that work or were switched off. One that is unplugged or broken is left out.
fn all() -> Vec<One> {
    let mut out: Vec<One> = vec![];
    unsafe {
        let mut n = 0;
        // A camera that is off has no live interface, so all of them are looked at.
        let every = CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &KSCATEGORY_VIDEO_CAMERA, None, every) != CR_SUCCESS {
            return out;
        }
        let mut list = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&KSCATEGORY_VIDEO_CAMERA, None, &mut list, every) != CR_SUCCESS {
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
            let (id, off) = (util::text(&id), problem == CM_PROB_DISABLED);
            if (off || status.contains(DN_STARTED)) && !out.iter().any(|c| c.id == id) {
                out.push(One { id, node, off });
            }
        }
    }
    out
}
/// The ones that were switched off here. Others were switched off for a reason of their own and are left alone.
fn list() -> PathBuf {
    util::data_dir().join("cameras-off.txt")
}
fn ours() -> Vec<String> {
    std::fs::read_to_string(list()).unwrap_or_default().lines().map(str::to_string).collect()
}
/// `cameras` are `(id, off)`. Which of them count: those that are on and ours, or all if there are no such.
fn count<'a>(cameras: &'a [(String, bool)], ours: &[String]) -> Vec<&'a (String, bool)> {
    let some: Vec<_> = cameras.iter().filter(|c| !c.1 || ours.contains(&c.0)).collect();
    if some.is_empty() {
        cameras.iter().collect()
    } else {
        some
    }
}
fn known() -> Vec<(String, bool)> {
    let cameras: Vec<_> = all().into_iter().map(|c| (c.id, c.off)).collect();
    count(&cameras, &ours()).into_iter().cloned().collect()
}
pub fn state() -> Camera {
    match known().as_slice() {
        [] => Camera::None,
        v if v.iter().all(|c| c.1) => Camera::Off,
        _ => Camera::On,
    }
}
/// Safe to stand between quotes on a command line.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || r"\&_{}.#-".contains(c))
}

/// Turn the cameras on or off. Waits for the user, who is asked by Windows. `spare`: programs with windows, where ending
/// one could lose something; everything else that is in the way is ended.
pub fn switch(on: bool, spare: &[u32]) -> Switched {
    let ids: Vec<String> = known().into_iter().filter(|c| c.1 == on && plain(&c.0)).map(|c| c.0).collect();
    if on {
        unlock();
    }
    if ids.is_empty() {
        return Switched::Done;
    }
    let spare = spare.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let request = [vec![(if on { "on" } else { "off" }).to_string(), spare], ids.clone()].concat().join(&BAR.to_string());
    let code = match errand::send(TASK, &request).map_or_else(|| ask(&format!("setup \"{request}\"")), Ok) {
        Ok(c) => c,
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Switched::Refused,
        Err(e) => {
            log::warn(format!("the camera could not be switched: {e}"));
            return Switched::Held(String::new());
        }
    };
    // What counts is how the cameras are. It can take a moment to show.
    let since = Instant::now();
    let there = || all().iter().filter(|c| ids.contains(&c.id)).all(|c| c.off != on);
    while code == DONE && !there() && since.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let code = if code == DONE && !there() { FAILED } else { code };
    if code != DONE {
        let who = if code == FAILED { String::new() } else { util::process_path(code - 1).map_or(String::new(), |p| util::file_stem(&p)) };
        log::warn(format!("the camera could not be switched: {code}"));
        return Switched::Held(who);
    }
    let kept = if on { std::fs::remove_file(list()) } else { std::fs::write(list(), [ours(), ids].concat().join("\n")) };
    if let Err(e) = kept {
        log::warn(format!("which cameras are off could not be noted: {:?}", e.kind()));
    }
    if !errand::settled(TASK) {
        log::warn("Windows will ask again the next time, for the task could not be made");
    }
    log::info(if on { "the camera was turned on" } else { "the camera was turned off" });
    Switched::Done
}
/// Before this program is removed: the cameras it switched off work again, and nothing stays behind, if the user agrees.
pub fn give_back() {
    if !ours().is_empty() && state() == Camera::Off {
        switch(true, &[]);
    }
    if errand::settled(TASK) {
        let _ = ask("remove all");
    }
}
/// Start this program once more, with the rights. Windows asks the user.
fn ask(args: &str) -> Result<u32> {
    let exe = std::env::current_exe().unwrap_or_default();
    elevated(&exe.to_string_lossy(), &format!("{OPTION} {args}"))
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
        let mut code = FAILED;
        if WaitForSingleObject(s.hProcess, 60_000) == WAIT_OBJECT_0 {
            GetExitCodeProcess(s.hProcess, &mut code)?;
        }
        let _ = CloseHandle(s.hProcess);
        Ok(code)
    }
}
/// The camera switches under Privacy in the settings of Windows may stand in the way of one that is on.
fn unlock() {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";
    for k in [STORE.to_string(), format!(r"{STORE}\NonPackaged")] {
        if util::reg_text(HKEY_CURRENT_USER, &k, "Value").is_some_and(|v| v == "Deny") {
            let _ = util::reg_set_text(HKEY_CURRENT_USER, &k, "Value", "Allow");
        }
    }
}

/// The part with the rights of an administrator. Alone, a request is only carried out; that is all the task can do. With
/// `setup` before it, the task is made too, so that Windows need not ask again.
pub fn helper(args: &[String]) -> u32 {
    match args {
        // Two words, for the task passes on only one.
        [remove, all] if remove == "remove" && all == "all" => {
            errand::clear(TASK);
            DONE
        }
        [request] => carry_out(request),
        [setup, request] if setup == "setup" => {
            let code = carry_out(request);
            // If this fails, Windows asks again the next time, and it is tried again.
            let _ = errand::settle(TASK, OPTION);
            code
        }
        _ => FAILED,
    }
}
/// `on` or `off`, programs to spare, and the cameras. It believes nothing it is told but the ids of cameras there are, and
/// it writes no files.
fn carry_out(request: &str) -> u32 {
    let parts: Vec<String> = request.split(BAR).map(str::to_string).collect();
    let [how, spare, ids @ ..] = parts.as_slice() else { return FAILED };
    let spare: Vec<u32> = spare.split(',').filter_map(|p| p.parse().ok()).collect();
    let cameras: Vec<One> = all().into_iter().filter(|c| ids.contains(&c.id)).collect();
    if cameras.len() != ids.len() || cameras.is_empty() {
        return FAILED;
    }
    if how == "on" {
        cameras.iter().for_each(turn_on);
        return DONE;
    }
    for c in &cameras {
        if let Err(code) = turn_off(c, &spare) {
            // All or none.
            cameras.iter().for_each(turn_on);
            return code;
        }
    }
    DONE
}
fn turn_on(c: &One) {
    unsafe { CM_Enable_DevNode(c.node, 0) };
    // It may also have been told to go off at the next start of Windows. Only its own tool takes that back.
    use std::os::windows::process::CommandExt;
    let tool = util::system_dir().join("pnputil.exe");
    let _ = std::process::Command::new(tool).args(["/enable-device", &c.id]).creation_flags(CREATE_NO_WINDOW.0).status();
}
fn turn_off(c: &One, spare: &[u32]) -> std::result::Result<(), u32> {
    let mut ended = vec![];
    // Some helpers are started again at once by the program that needs them.
    for _ in 0..10 {
        match unsafe { CM_Disable_DevNode(c.node, CM_DISABLE_UI_NOT_OK | CM_DISABLE_PERSIST) } {
            CR_SUCCESS => return Ok(()),
            CR_REMOVE_VETOED => {}
            _ => return Err(FAILED),
        }
        let since = Instant::now();
        let who = loop {
            // Windows needs a moment to write down who it was.
            match holder(&c.id).filter(|p| !ended.contains(p)) {
                Some(p) => break p,
                None if since.elapsed() > Duration::from_secs(2) => return Err(FAILED),
                None => std::thread::sleep(Duration::from_millis(100)),
            }
        };
        if spare.contains(&who) || !end(who) {
            return Err(who + 1);
        }
        ended.push(who);
    }
    Err(FAILED)
}
/// The program that kept Windows from switching a device off a moment ago.
fn holder(id: &str) -> Option<u32> {
    latest(5000).filter(|(_, device)| device.trim().eq_ignore_ascii_case(id)).map(|x| x.0)
}
/// The last such refusal in the log of Windows, not older than `ms`: the program and the device.
pub fn latest(ms: u64) -> Option<(u32, String)> {
    let q = format!("*[System[Provider[@Name='Microsoft-Windows-Kernel-PnP'] and (EventID=225) and TimeCreated[timediff(@SystemTime) <= {ms}]]]");
    unsafe {
        let r = EvtQuery(None, w!("System"), &HSTRING::from(q), EvtQueryChannelPath.0 | EvtQueryReverseDirection.0).ok()?;
        let (mut found, mut n) = ([0isize; 1], 0);
        let next = EvtNext(r, &mut found, 1000, 0, &mut n);
        let mut text = vec![0u16; 16384];
        let mut out = None;
        if next.is_ok() && n == 1 {
            let e = EVT_HANDLE(found[0]);
            let (mut used, mut parts) = (0, 0);
            if EvtRender(None, e, EvtRenderEventXml.0, text.len() as u32 * 2, Some(text.as_mut_ptr().cast()), &mut used, &mut parts).is_ok() {
                out = refusal(&util::text(&text));
            }
            let _ = EvtClose(e);
        }
        let _ = EvtClose(r);
        out
    }
}
fn refusal(xml: &str) -> Option<(u32, String)> {
    let data = |name: &str| {
        let rest = xml.split_once(&format!("Name='{name}'>"))?.1;
        Some(rest.split_once('<')?.0.replace("&amp;", "&"))
    };
    Some((data("ProcessId")?.parse().ok()?, data("DeviceInstance")?))
}
fn end(pid: u32) -> bool {
    let Some(path) = util::process_path(pid) else { return false };
    let path = path.to_lowercase();
    let windows = util::system_dir().parent().map_or(String::new(), |p| p.to_string_lossy().to_lowercase());
    if path.starts_with(&windows) {
        // The service that hands out pictures from cameras may be stopped; it starts again when it is needed.
        use std::os::windows::process::CommandExt;
        let stop = || std::process::Command::new(util::system_dir().join("net.exe")).args(["stop", "FrameServer", "/y"]).creation_flags(CREATE_NO_WINDOW.0).status();
        return path.ends_with(r"\svchost.exe") && stop().is_ok_and(|s| s.success());
    }
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) else { return false };
        let done = TerminateProcess(p, 1).is_ok() && WaitForSingleObject(p, 3000) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        done
    }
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
    fn who_was_in_the_way() {
        let xml =
            r"<Event><EventData><Data Name='ProcessId'>30332</Data><Data Name='ProcessName'>\Device\x.exe</Data><Data Name='DeviceInstance'>USB\VID_1&amp;MI_00\8&amp;0</Data></EventData></Event>";
        assert_eq!(refusal(xml), Some((30332, r"USB\VID_1&MI_00\8&0".into())));
        assert_eq!(refusal("<Event/>"), None);
    }
    #[test]
    fn cameras_that_others_switched_off_do_not_count() {
        let c = |v: &[(&str, bool)]| v.iter().map(|x| (x.0.to_string(), x.1)).collect::<Vec<_>>();
        let of = |v: &[(&str, bool)], ours: &[&str]| count(&c(v), &ours.iter().map(|s| s.to_string()).collect::<Vec<_>>()).iter().map(|x| x.0.clone()).collect::<Vec<_>>();
        assert_eq!(of(&[("a", false), ("old", true)], &[]), ["a"]);
        assert_eq!(of(&[("a", true), ("old", true)], &["a"]), ["a"], "ours is off, so it can come back alone");
        assert_eq!(of(&[("old", true)], &[]), ["old"], "the only one there is");
    }
    #[test]
    fn the_helper_believes_little() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        for bad in [&[][..], &["off"], &["off|"], &[r"off||USB\NOT\THERE"], &["on|1|C:"], &["off", "", "x"], &["other", "off||x"]] {
            assert_eq!(helper(&s(bad)), FAILED);
        }
    }
}
