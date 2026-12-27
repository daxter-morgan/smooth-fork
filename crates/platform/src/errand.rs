//! One errand that needs the rights of an administrator, allowed by the user once instead of every time.
//!
//! The first time, Windows asks. The part that then has the rights leaves a copy of this program where only administrators
//! can write, and a task for the scheduler of Windows that starts that copy with one option and nothing else. From then on
//! the task is started instead. Whoever starts it can do no more than that option does, and cannot put another program in
//! its place.
use crate::log;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

/// What the scheduler says of a task that is still at work.
const RUNNING: i32 = 0x41301;

/// Where the copy is. Asked of Windows, for a variable could be anything.
fn place() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(|s| Path::new(&s).join("Smooth helper"))
    }
}
fn copy() -> Option<PathBuf> {
    place().map(|p| p.join("smooth-helper.exe"))
}
fn tasks() -> Result<ITaskFolder> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let no = VARIANT::default();
        s.Connect(&no, &no, &no, &no)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}
fn xml(exe: &Path, option: &str, highest: bool) -> String {
    let exe = exe.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    let level = if highest { "HighestAvailable" } else { "LeastPrivilege" };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<RegistrationInfo><Description>Lets Smooth turn the camera off and on without asking each time.</Description></RegistrationInfo>
<Triggers/>
<Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>{level}</RunLevel></Principal></Principals>
<Settings>
<MultipleInstancesPolicy>Queue</MultipleInstancesPolicy>
<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
<AllowStartOnDemand>true</AllowStartOnDemand>
<ExecutionTimeLimit>PT2M</ExecutionTimeLimit>
<Priority>4</Priority>
</Settings>
<Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{option} "$(Arg0)"</Arguments></Exec></Actions>
</Task>"#
    )
}
/// Make the task, or replace it.
pub fn register(name: &str, exe: &Path, option: &str, highest: bool) -> Result<()> {
    let no = VARIANT::default();
    unsafe { tasks()?.RegisterTask(&BSTR::from(name), &BSTR::from(xml(exe, option, highest)), TASK_CREATE_OR_UPDATE.0, &no, &no, TASK_LOGON_INTERACTIVE_TOKEN, &no)? };
    Ok(())
}
pub fn forget(name: &str) -> Result<()> {
    unsafe { tasks()?.DeleteTask(&BSTR::from(name), 0) }
}
/// Start the task, wait for it, and give back what it ended with. `None` if there is no such task or it does not start.
pub fn run(name: &str, request: &str) -> Option<u32> {
    let folder = tasks().ok()?;
    let name = BSTR::from(name);
    unsafe {
        let task = folder.GetTask(&name).ok()?;
        let before = task.LastRunTime().unwrap_or(0.0);
        if let Err(e) = task.Run(&VARIANT::from(BSTR::from(request))) {
            log::warn(format!("the task did not start: {e}"));
            return None;
        }
        let since = Instant::now();
        let mut began = false;
        let mut last = None;
        while since.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(40));
            let task = folder.GetTask(&name).ok()?;
            // In this order, for these change one after the other while we look.
            began |= task.LastRunTime().is_ok_and(|t| t != before);
            let busy = matches!(task.State().ok()?, TASK_STATE_RUNNING | TASK_STATE_QUEUED);
            began |= busy;
            let code = task.LastTaskResult().unwrap_or(RUNNING);
            let now = (began && !busy && code != RUNNING).then_some(code);
            // For a moment around its beginning and its end it may still be the one of the time before.
            if now.is_some() && now == last {
                return now.map(|c| c as u32);
            }
            last = now;
            if !began && since.elapsed() > Duration::from_secs(6) {
                log::warn("the task did not begin");
                return None;
            }
        }
        log::warn("the task did not come to an end");
        None
    }
}
/// The same, but only if the copy is where it should be.
pub fn send(name: &str, request: &str) -> Option<u32> {
    copy().filter(|c| c.is_file()).and_then(|_| run(name, request))
}
/// Needs the rights: leave the copy and the task behind.
pub fn settle(name: &str, option: &str) -> Result<()> {
    let to = copy().ok_or_else(Error::empty)?;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::copy(std::env::current_exe()?, &to)?;
    register(name, &to, option, true)
}
pub fn settled(name: &str) -> bool {
    copy().is_some_and(|c| c.is_file()) || tasks().is_ok_and(|f| unsafe { f.GetTask(&BSTR::from(name)).is_ok() })
}
/// Needs the rights: take both away. The folder only if nothing else is in it.
pub fn clear(name: &str) {
    let _ = forget(name);
    if let (Some(file), Some(dir)) = (copy(), place()) {
        let _ = std::fs::remove_file(file);
        let _ = std::fs::remove_dir(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_task_starts_one_program_with_one_option() {
        let x = xml(Path::new(r"C:\A & B\x.exe"), "--camera", true);
        assert!(x.contains(r"<Command>C:\A &amp; B\x.exe</Command><Arguments>--camera "), "{x}");
        assert!(x.contains("HighestAvailable") && !xml(Path::new("x"), "", false).contains("HighestAvailable"));
        assert!(place().is_some_and(|p| p.is_absolute()));
    }
}
