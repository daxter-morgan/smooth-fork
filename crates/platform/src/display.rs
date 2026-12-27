//! What is shown on which screen, and how often it is drawn there.
use crate::util::text;
use crate::Post;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;

/// How the screens share the picture, as with Win+P.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    First,
    Same,
    Extend,
    Second,
}
impl Layout {
    pub const ALL: [Layout; 4] = [Layout::First, Layout::Same, Layout::Extend, Layout::Second];
    fn flag(self) -> SET_DISPLAY_CONFIG_FLAGS {
        match self {
            Layout::First => SDC_TOPOLOGY_INTERNAL,
            Layout::Same => SDC_TOPOLOGY_CLONE,
            Layout::Extend => SDC_TOPOLOGY_EXTEND,
            Layout::Second => SDC_TOPOLOGY_EXTERNAL,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Output {
    /// What Windows calls it: `\\.\DISPLAY1`.
    pub id: String,
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub rate: u32,
    /// Those it can do at this size, the fastest first.
    pub rates: Vec<u32>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Display {
    pub outputs: Vec<Output>,
    /// Screens that are plugged in, in use or not.
    pub connected: usize,
    pub layout: Option<Layout>,
    /// This one has a new rate that nobody has said yes to yet.
    pub trial: Option<String>,
    /// Windows did not do the last thing it was asked.
    pub refused: bool,
}
#[derive(Clone, Debug)]
pub enum Cmd {
    Refresh,
    Layout(Layout),
    Rate(String, u32),
    /// Keep the new rate, or go back.
    Keep(bool),
}
/// A screen that shows nothing at the new rate cannot be used to say so.
pub const TRIAL: Duration = Duration::from_secs(15);

type Config = (Vec<DISPLAYCONFIG_PATH_INFO>, DISPLAYCONFIG_TOPOLOGY_ID);
fn query(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Option<Config> {
    unsafe {
        // Screens may come between the two questions.
        for _ in 0..3 {
            let (mut n, mut m) = (0, 0);
            GetDisplayConfigBufferSizes(flags, &mut n, &mut m).ok().ok()?;
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
            let mut id = DISPLAYCONFIG_TOPOLOGY_ID::default();
            let want = (flags == QDC_DATABASE_CURRENT).then_some(&mut id as *mut _);
            match QueryDisplayConfig(flags, &mut n, paths.as_mut_ptr(), &mut m, modes.as_mut_ptr(), want) {
                ERROR_SUCCESS => {
                    paths.truncate(n as usize);
                    return Some((paths, id));
                }
                ERROR_INSUFFICIENT_BUFFER => {}
                _ => return None,
            }
        }
        None
    }
}
fn mode(id: &str, n: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsW(&HSTRING::from(id), n, &mut d) }.as_bool().then_some(d)
}
/// Rates of the same picture, each once, the fastest first.
fn rates(now: &DEVMODEW, all: impl Iterator<Item = DEVMODEW>) -> Vec<u32> {
    const INTERLACED: u32 = 2;
    let like = |d: &DEVMODEW| (d.dmPelsWidth, d.dmPelsHeight, d.dmBitsPerPel);
    // 0 and 1 stand for whatever the hardware does by itself.
    let plain = |d: &DEVMODEW| unsafe { d.Anonymous2.dmDisplayFlags & INTERLACED == 0 } && d.dmDisplayFrequency > 1;
    let mut v: Vec<u32> = all.filter(|d| like(d) == like(now) && plain(d)).map(|d| d.dmDisplayFrequency).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v
}
fn look() -> Display {
    let mut out = Display::default();
    unsafe {
        for p in query(QDC_ONLY_ACTIVE_PATHS).map(|q| q.0).unwrap_or_default() {
            let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            s.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of_val(&s) as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id };
            let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            t.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size: size_of_val(&t) as u32, adapterId: p.targetInfo.adapterId, id: p.targetInfo.id };
            if DisplayConfigGetDeviceInfo(&mut s.header) != 0 {
                continue;
            }
            let id = text(&s.viewGdiDeviceName);
            // Screens that show the same share one picture.
            if out.outputs.iter().any(|o| o.id == id) {
                continue;
            }
            let Some(now) = mode(&id, ENUM_CURRENT_SETTINGS) else { continue };
            let name = if DisplayConfigGetDeviceInfo(&mut t.header) == 0 { text(&t.monitorFriendlyDeviceName) } else { String::new() };
            let all = (0..).map_while(|n| mode(&id, ENUM_DISPLAY_SETTINGS_MODE(n)));
            out.outputs.push(Output { rates: rates(&now, all), id, name, w: now.dmPelsWidth, h: now.dmPelsHeight, rate: now.dmDisplayFrequency });
        }
        if let Some((all, _)) = query(QDC_ALL_PATHS) {
            let mut v: Vec<_> = all.iter().filter(|p| p.targetInfo.targetAvailable.as_bool()).map(|p| (p.targetInfo.adapterId.HighPart, p.targetInfo.adapterId.LowPart, p.targetInfo.id)).collect();
            v.sort_unstable();
            v.dedup();
            out.connected = v.len();
        }
        out.layout = query(QDC_DATABASE_CURRENT).and_then(|q| match q.1 {
            DISPLAYCONFIG_TOPOLOGY_INTERNAL => Some(Layout::First),
            DISPLAYCONFIG_TOPOLOGY_CLONE => Some(Layout::Same),
            DISPLAYCONFIG_TOPOLOGY_EXTEND => Some(Layout::Extend),
            DISPLAYCONFIG_TOPOLOGY_EXTERNAL => Some(Layout::Second),
            _ => None,
        });
    }
    out
}
fn arrange(l: Layout, really: bool) -> bool {
    unsafe { SetDisplayConfig(None, None, l.flag() | if really { SDC_APPLY } else { SDC_VALIDATE }) == 0 }
}
/// Without `flags` it lasts until the next start of Windows at most.
fn put(id: &str, m: &DEVMODEW, flags: CDS_TYPE) -> bool {
    unsafe { ChangeDisplaySettingsExW(&HSTRING::from(id), Some(m), None, flags, None) == DISP_CHANGE_SUCCESSFUL }
}
fn at_rate(id: &str, hz: u32) -> Option<(DEVMODEW, DEVMODEW)> {
    let old = mode(id, ENUM_CURRENT_SETTINGS)?;
    let new = DEVMODEW { dmDisplayFrequency: hz, dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL | DM_DISPLAYFREQUENCY, ..old };
    put(id, &new, CDS_TEST).then_some((old, new))
}
/// Whether Windows would do all this. Changes nothing.
pub fn rehearse() -> Vec<(String, bool)> {
    let mut v: Vec<_> = Layout::ALL.iter().map(|l| (format!("{l:?}"), arrange(*l, false))).collect();
    for o in look().outputs {
        v.extend(o.rates.iter().map(|r| (format!("{} {r} Hz", o.name), at_rate(&o.id, *r).is_some())));
    }
    v
}

/// Runs until the sender is dropped.
pub fn start(post: Post<Display>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("display", move || {
        // The screen, how it was, how it is now, and until when.
        let mut trial: Option<(String, DEVMODEW, DEVMODEW, Instant)> = None;
        let mut last = None;
        loop {
            let next = match &trial {
                Some(t) => rx.recv_timeout(t.3.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let gone = matches!(next, Err(RecvTimeoutError::Disconnected));
            let mut done = true;
            // Whatever else is asked for, an answer that did not come is a no.
            let answer = matches!(next, Ok(Cmd::Keep(true)));
            if !matches!(next, Ok(Cmd::Refresh)) {
                if let Some((id, old, new, _)) = trial.take() {
                    done = if answer { put(&id, &new, CDS_UPDATEREGISTRY) } else { put(&id, &old, CDS_TYPE(0)) };
                }
            }
            if gone {
                return;
            }
            match next {
                Ok(Cmd::Layout(l)) => done = arrange(l, true),
                Ok(Cmd::Rate(id, hz)) => match at_rate(&id, hz) {
                    Some((old, new)) if put(&id, &new, CDS_TYPE(0)) => trial = Some((id, old, new, Instant::now() + TRIAL)),
                    _ => done = false,
                },
                _ => {}
            }
            if !done {
                crate::log::warn("the screens could not be changed");
            }
            let now = Display { trial: trial.as_ref().map(|t| t.0.clone()), refused: !done, ..look() };
            if last.as_ref() != Some(&now) {
                last = Some(now.clone());
                post(now);
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_of_the_same_picture() {
        let d = |w, hz, flags| {
            let mut d = DEVMODEW { dmPelsWidth: w, dmPelsHeight: 1080, dmBitsPerPel: 32, dmDisplayFrequency: hz, ..Default::default() };
            d.Anonymous2.dmDisplayFlags = flags;
            d
        };
        let all = [d(1920, 60, 0), d(1920, 144, 0), d(1920, 60, 0), d(1280, 240, 0), d(1920, 30, 2), d(1920, 1, 0)];
        assert_eq!(rates(&all[0].clone(), all.into_iter()), [144, 60]);
    }
}
