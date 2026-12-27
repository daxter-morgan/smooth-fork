//! Volume, outputs, per-app volume, and the live levels behind the music animation.
#![allow(non_snake_case)] // for `IPolicyConfig`, whose names are not ours
use crate::util::{process_path, take};
use crate::Post;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use windows::Win32::Foundation::{PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub headphones: bool,
}
/// How exactly a device is fed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// Samples in a second.
    pub rate: u32,
    pub bits: u16,
    pub channels: u16,
}
impl Format {
    /// Kilobits in a second.
    pub fn bitrate(&self) -> u32 {
        (self.rate as u64 * self.bits as u64 * self.channels as u64 / 1000) as u32
    }
}
/// The one of `all` with this rate that is closest to `bits`: not every depth goes with every rate.
pub fn closest(all: &[Format], rate: u32, bits: u16) -> Option<Format> {
    all.iter().filter(|f| f.rate == rate).min_by_key(|f| (f.bits.abs_diff(bits), std::cmp::Reverse(f.bits))).copied()
}
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// Program path, or empty for system sounds.
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    pub playing: bool,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sound {
    pub volume: f32,
    pub muted: bool,
    /// Id of the output in use; empty when there is none.
    pub device: String,
    pub devices: Vec<Device>,
    pub sessions: Vec<Session>,
    /// Microphones and the like.
    pub inputs: Vec<Device>,
    pub input: String,
    pub input_volume: f32,
    /// Not one of them can be heard.
    pub input_muted: bool,
    /// All of them are switched off here, so there are no inputs for any program.
    pub input_off: bool,
    /// Of the output. Known only while someone is looking, as are those it could have.
    pub format: Option<Format>,
    pub formats: Vec<Format>,
    /// The device did not take the last one.
    pub refused: bool,
}
#[derive(Clone, Debug)]
pub enum Cmd {
    Refresh,
    Volume(f32),
    /// Change by hundredths.
    Step(i32),
    ToggleMute,
    /// Use this output, or this input.
    Device(String),
    InputVolume(f32),
    MuteInputs(bool),
    /// Switch every microphone off, or give back those that were.
    BlockInputs(bool),
    Format(Format),
    Session(String, f32),
    SessionMute(String, bool),
    /// Keep the per-app list fresh; only while someone is looking at it.
    Watch(bool),
}

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a(&self) -> HRESULT;
    fn GetDeviceFormat(&self, id: PCWSTR, factory: BOOL, out: *mut *mut WAVEFORMATEX) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn SetDeviceFormat(&self, id: PCWSTR, device: *const WAVEFORMATEX, mix: *const WAVEFORMATEX) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    fn SetEndpointVisibility(&self, id: PCWSTR, visible: BOOL) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Listener(Sender<Cmd>);
impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Cmd::Refresh);
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(Cmd::Refresh);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Cmd::Refresh);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn devices(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Vec<Device>> {
    unsafe {
        let c = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let mut out = vec![];
        for i in 0..c.GetCount()? {
            let d = c.Item(i)?;
            let p = d.OpenPropertyStore(STGM_READ)?;
            let key = PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid };
            let form = p.GetValue(&PKEY_AudioEndpoint_FormFactor).ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or(1);
            out.push(Device { id: take(d.GetId()?), name: p.GetValue(&key)?.to_string(), headphones: matches!(form as i32, 3 | 5) });
        }
        Ok(out)
    }
}

fn policy() -> Result<IPolicyConfig> {
    unsafe { CoCreateInstance(&POLICY, None, CLSCTX_ALL) }
}
/// The format of a device and the places of its speakers.
fn format(id: &str) -> Option<(Format, u32)> {
    unsafe {
        let mut p = std::ptr::null_mut();
        policy().ok()?.GetDeviceFormat(PCWSTR(HSTRING::from(id).as_ptr()), false.into(), &mut p).ok().ok()?;
        if p.is_null() {
            return None;
        }
        let f = *p;
        let long = f.wFormatTag as u32 == WAVE_FORMAT_EXTENSIBLE && f.cbSize as usize >= size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>();
        let (bits, mask) = if long {
            let x = *(p as *const WAVEFORMATEXTENSIBLE);
            (x.Samples.wValidBitsPerSample, x.dwChannelMask)
        } else {
            (f.wBitsPerSample, 0)
        };
        CoTaskMemFree(Some(p as _));
        Some((Format { rate: f.nSamplesPerSec, bits, channels: f.nChannels }, mask))
    }
}
fn wave(f: Format, room: u16, mask: u32, kind: GUID) -> WAVEFORMATEXTENSIBLE {
    let block = f.channels * room / 8;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: f.channels,
            nSamplesPerSec: f.rate,
            nAvgBytesPerSec: f.rate * block as u32,
            nBlockAlign: block,
            wBitsPerSample: room,
            cbSize: (size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>()) as u16,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: f.bits },
        dwChannelMask: mask,
        SubFormat: kind,
    }
}
/// How the device wants this format, if it can do it. Some keep 24 bits in the room of 32.
fn fitting(c: &IAudioClient, f: Format, mask: u32) -> Option<WAVEFORMATEXTENSIBLE> {
    let rooms: &[u16] = if f.bits == 24 { &[24, 32] } else { &[f.bits] };
    rooms.iter().map(|r| wave(f, *r, mask, KSDATAFORMAT_SUBTYPE_PCM)).find(|w| unsafe { c.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, w as *const _ as _, None) } == S_OK)
}
const RATES: [u32; 8] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000];
/// What the device can do. Asking neither plays nor changes anything.
fn formats(d: &IMMDevice, now: Format, mask: u32) -> Vec<Format> {
    let Ok(c) = (unsafe { d.Activate::<IAudioClient>(CLSCTX_ALL, None) }) else { return vec![now] };
    let all = RATES.iter().flat_map(|r| [16, 24, 32].map(|b| Format { rate: *r, bits: b, ..now }));
    let mut v: Vec<_> = all.filter(|f| *f == now || fitting(&c, *f, mask).is_some()).collect();
    if !v.contains(&now) {
        v.push(now);
        v.sort_by_key(|f| (f.rate, f.bits));
    }
    v
}
fn set_format(d: &IMMDevice, id: &str, f: Format) -> bool {
    let Some((now, mask)) = format(id) else { return false };
    let want = Format { channels: now.channels, ..f };
    unsafe {
        let Ok(c) = d.Activate::<IAudioClient>(CLSCTX_ALL, None) else { return false };
        let Some(w) = fitting(&c, want, mask) else { return false };
        // Windows mixes in floating point, whatever the device gets.
        let mix = wave(Format { bits: 32, ..want }, 32, mask, KSDATAFORMAT_SUBTYPE_IEEE_FLOAT);
        let done = policy().is_ok_and(|p| p.SetDeviceFormat(PCWSTR(HSTRING::from(id).as_ptr()), &w as *const _ as _, &mix as *const _ as _).is_ok());
        done && format(id).is_some_and(|n| n.0 == want)
    }
}

/// The volume of an input.
struct Mic {
    id: String,
    volume: IAudioEndpointVolume,
}
impl Mic {
    fn muted(&self) -> bool {
        unsafe { self.volume.GetMute() }.is_ok_and(|m| m.as_bool())
    }
}
fn silence(mics: &[Mic], hushed: &mut Vec<String>) {
    for m in mics.iter().filter(|m| !m.muted()) {
        match unsafe { m.volume.SetMute(true, std::ptr::null()) } {
            Ok(()) if !hushed.contains(&m.id) => hushed.push(m.id.clone()),
            Ok(()) => {}
            Err(e) => crate::log::warn(format!("a microphone could not be muted: {e}")),
        }
    }
}
/// Which to let speak again: those we silenced and the one in use. If none is known to be ours, all of them.
fn wake(all: &[&str], ours: &[String], current: &str) -> Vec<bool> {
    all.iter().map(|id| ours.is_empty() || *id == current || ours.iter().any(|o| o == id)).collect()
}

type Control = (IAudioSessionControl2, ISimpleAudioVolume, String);
fn controls(d: &IMMDevice) -> Result<Vec<Control>> {
    unsafe {
        let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
        let l = m.GetSessionEnumerator()?;
        let mut out = vec![];
        for i in 0..l.GetCount()? {
            let c: IAudioSessionControl2 = l.GetSession(i)?.cast()?;
            if c.GetState()? == AudioSessionStateExpired {
                continue;
            }
            let exe = if c.IsSystemSoundsSession().0 == 0 { String::new() } else { c.GetProcessId().ok().and_then(process_path).unwrap_or_default() };
            if exe.is_empty() && c.IsSystemSoundsSession().0 != 0 {
                continue;
            }
            let v = c.cast()?;
            out.push((c, v, exe));
        }
        Ok(out)
    }
}
fn sessions(d: &IMMDevice) -> Vec<Session> {
    let mut out: Vec<Session> = vec![];
    for (c, v, exe) in controls(d).unwrap_or_default() {
        unsafe {
            let s = Session { exe, volume: v.GetMasterVolume().unwrap_or(1.0), muted: v.GetMute().is_ok_and(|m| m.as_bool()), playing: c.GetState().is_ok_and(|s| s == AudioSessionStateActive) };
            match out.iter_mut().find(|o| o.exe == s.exe) {
                Some(o) => o.playing |= s.playing,
                None => out.push(s),
            }
        }
    }
    out.sort_by_key(|s| (s.exe.is_empty(), !s.playing, s.exe.to_lowercase()));
    out
}

/// Switch a microphone off for every program, as *Disable* does in the sound settings of Windows, or on again. Muting is
/// left to the device by most of them, and not every device does as it is told.
pub fn allow(id: &str, on: bool) -> bool {
    let done = policy().and_then(|p| unsafe { p.SetEndpointVisibility(PCWSTR(HSTRING::from(id).as_ptr()), on.into()).ok() });
    done.inspect_err(|e| crate::log::warn(format!("a microphone could not be switched: {e}"))).is_ok()
}
/// The programs that listen to any microphone right now, by their paths. Windows no longer writes this down where others
/// can read it, but whoever records through it has a session with the device.
pub fn listeners() -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let Ok(e) = enumerator() else { return out };
    for d in devices(&e, eCapture).unwrap_or_default() {
        let Ok(d) = (unsafe { e.GetDevice(&HSTRING::from(&d.id)) }) else { continue };
        for s in sessions(&d) {
            if s.playing && !s.exe.is_empty() && !out.contains(&s.exe) {
                out.push(s.exe);
            }
        }
    }
    out
}

/// For finding faults: the id and name of each microphone, whether it mutes itself, how loud it is now, and who listens.
pub fn inputs_in_detail() -> Vec<(String, String, bool, f32, Vec<String>)> {
    let mut out = vec![];
    let Ok(e) = enumerator() else { return out };
    for d in devices(&e, eCapture).unwrap_or_default() {
        unsafe {
            let Ok(x) = e.GetDevice(&HSTRING::from(&d.id)) else { continue };
            let own = x.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).and_then(|v| v.QueryHardwareSupport()).unwrap_or(0) & ENDPOINT_HARDWARE_SUPPORT_MUTE != 0;
            let loud = x.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).and_then(|m| m.GetPeakValue()).unwrap_or(-1.0);
            let who = sessions(&x).into_iter().filter(|s| s.playing).map(|s| crate::util::file_stem(&s.exe)).collect();
            out.push((d.id, d.name, own, loud, who));
        }
    }
    out
}

/// Runs until the sender is dropped.
/// The microphones that were switched off here, and which were the usual ones for each role before.
#[derive(Clone, Debug, Default, PartialEq)]
struct Blocked {
    usual: [String; 3],
    ids: Vec<String>,
}
const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];
impl Blocked {
    /// It has to outlive this program, or nobody would know what to switch on again.
    fn file() -> std::path::PathBuf {
        crate::util::data_dir().join("microphones-off.txt")
    }
    fn parse(t: &str) -> Option<Blocked> {
        let mut l = t.lines().map(str::to_string);
        let usual = [l.next()?, l.next()?, l.next()?];
        Some(Blocked { usual, ids: l.filter(|i| !i.is_empty()).collect() }).filter(|b| !b.ids.is_empty())
    }
    fn text(&self) -> String {
        self.usual.iter().chain(&self.ids).map(|s| format!("{s}\n")).collect()
    }
    fn load() -> Option<Blocked> {
        Blocked::parse(&std::fs::read_to_string(Blocked::file()).ok()?)
    }
    /// Switch these off too. `false` if one stays on.
    fn add(&mut self, inputs: &[Device]) -> bool {
        for d in inputs.iter().filter(|d| !self.ids.contains(&d.id)).collect::<Vec<_>>() {
            self.ids.push(d.id.clone());
        }
        if let Err(e) = std::fs::write(Blocked::file(), self.text()) {
            crate::log::warn(format!("the microphones stay on, for which they are could not be noted: {:?}", e.kind()));
            return false;
        }
        // All of them are tried.
        let failed = inputs.iter().filter(|d| !allow(&d.id, false)).count();
        crate::log::info(format!("microphones turned off: {}, not possible: {failed}", inputs.len() - failed));
        failed == 0
    }
    fn undo(&self) {
        let failed = self.ids.iter().filter(|i| !allow(i, true)).count();
        crate::log::info(format!("microphones turned on: {}, not possible: {failed}", self.ids.len() - failed));
        // Meanwhile Windows may have settled for another one.
        std::thread::sleep(std::time::Duration::from_millis(250));
        if let Ok(p) = policy() {
            for (id, role) in self.usual.iter().zip(ROLES).filter(|u| !u.0.is_empty()) {
                let _ = unsafe { p.SetDefaultEndpoint(PCWSTR(HSTRING::from(id).as_ptr()), role).ok() };
            }
        }
        let _ = std::fs::remove_file(Blocked::file());
    }
}
/// Before this program is removed: what it switched off works again.
pub fn give_back() {
    let (tx, rx) = channel();
    crate::util::thread("microphones", move || {
        if let Some(b) = Blocked::load() {
            b.undo();
        }
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(10));
}

pub fn start(post: Post<Sound>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("sound", move || unsafe {
        let Ok(e) = enumerator() else { return };
        let on_volume: IAudioEndpointVolumeCallback = Listener(own.clone()).into();
        let on_device: IMMNotificationClient = Listener(own.clone()).into();
        let _ = e.RegisterEndpointNotificationCallback(&on_device);
        let mut open: Option<(IMMDevice, IAudioEndpointVolume, String)> = None;
        let mut mics: Vec<Mic> = vec![];
        // The inputs that were silenced here.
        let mut hushed: Vec<String> = vec![];
        // They are to be silent, and so is one that is plugged in now.
        let mut hush = false;
        let mut blocked = Blocked::load();
        // What the output can do, by its id. It takes a moment to find out.
        let mut able: Option<(String, Vec<Format>)> = None;
        let mut refused = false;
        let mut last = Sound::default();
        let mut watch = false;
        let mut next = Cmd::Refresh;
        // Taken from the queue, but not yet its turn.
        let mut kept = None;
        loop {
            let current = e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok();
            let id = current.as_ref().and_then(|d| d.GetId().ok()).map(take).unwrap_or_default();
            if open.as_ref().map_or("", |o| o.2.as_str()) != id {
                if let Some(o) = open.take() {
                    let _ = o.1.UnregisterControlChangeNotify(&on_volume);
                }
                if let Some(d) = current {
                    if let Ok(v) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        let _ = v.RegisterControlChangeNotify(&on_volume);
                        open = Some((d, v, id.clone()));
                    }
                }
            }
            let mut inputs = devices(&e, eCapture).unwrap_or_default();
            let usual = |role| e.GetDefaultAudioEndpoint(eCapture, role).and_then(|d| d.GetId()).map(take).unwrap_or_default();
            let mut stays = false;
            match (&next, &mut blocked) {
                (Cmd::BlockInputs(true), b) => stays = !b.get_or_insert_with(|| Blocked { usual: ROLES.map(usual), ids: vec![] }).add(&inputs),
                (Cmd::BlockInputs(false), b) => {
                    if let Some(b) = b.take() {
                        b.undo();
                    }
                }
                // One that is plugged in now. If one of ours is on, somebody wanted it back.
                (_, Some(b)) if !inputs.is_empty() && !inputs.iter().any(|d| b.ids.contains(&d.id)) => stays = !b.add(&inputs),
                _ => {}
            }
            if blocked.is_some() || matches!(next, Cmd::BlockInputs(_)) {
                inputs = devices(&e, eCapture).unwrap_or_default();
            }
            if !mics.iter().map(|m| &m.id).eq(inputs.iter().map(|d| &d.id)) {
                for m in mics.drain(..) {
                    let _ = m.volume.UnregisterControlChangeNotify(&on_volume);
                }
                for d in &inputs {
                    let Ok(volume) = e.GetDevice(&HSTRING::from(&d.id)).and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)) else { continue };
                    let _ = volume.RegisterControlChangeNotify(&on_volume);
                    mics.push(Mic { id: d.id.clone(), volume });
                }
                if hush || stays {
                    silence(&mics, &mut hushed);
                }
            }
            let input = |e: &IMMDeviceEnumerator| e.GetDefaultAudioEndpoint(eCapture, eMultimedia).and_then(|d| d.GetId()).map(take).unwrap_or_default();
            match &next {
                Cmd::InputVolume(x) => {
                    let current = input(&e);
                    if let Some(m) = mics.iter().find(|m| m.id == current) {
                        let _ = m.volume.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null());
                    }
                }
                // Better than nothing.
                Cmd::BlockInputs(true) if stays => silence(&mics, &mut hushed),
                Cmd::MuteInputs(true) => {
                    silence(&mics, &mut hushed);
                }
                Cmd::MuteInputs(false) => {
                    let ids: Vec<&str> = mics.iter().map(|m| m.id.as_str()).collect();
                    for (m, _) in mics.iter().zip(wake(&ids, &hushed, &input(&e))).filter(|m| m.1) {
                        let _ = m.volume.SetMute(false, std::ptr::null());
                    }
                    hushed.clear();
                }
                _ => {}
            }
            if let Some((d, v, id)) = &open {
                match &next {
                    Cmd::Format(f) => {
                        refused = !set_format(d, id, *f);
                        if refused {
                            crate::log::warn("the output did not take the format");
                        }
                    }
                    Cmd::Volume(x) => {
                        let _ = v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null());
                        let _ = v.SetMute(*x <= 0.001, std::ptr::null());
                    }
                    Cmd::Step(n) => {
                        let now = v.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                        let x = ((now * 100.0).round() + *n as f32) / 100.0;
                        let _ = v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null());
                        let _ = v.SetMute(x <= 0.001, std::ptr::null());
                    }
                    Cmd::ToggleMute => {
                        let m = v.GetMute().is_ok_and(|m| m.as_bool());
                        let _ = v.SetMute(!m, std::ptr::null());
                    }
                    Cmd::Session(exe, x) => {
                        for (_, s, _) in controls(d).unwrap_or_default().iter().filter(|c| c.2 == *exe) {
                            let _ = s.SetMasterVolume(x.clamp(0.0, 1.0), std::ptr::null());
                            let _ = s.SetMute(false, std::ptr::null());
                        }
                    }
                    Cmd::SessionMute(exe, m) => {
                        for (_, s, _) in controls(d).unwrap_or_default().iter().filter(|c| c.2 == *exe) {
                            let _ = s.SetMute(*m, std::ptr::null());
                        }
                    }
                    _ => {}
                }
            }
            match &next {
                Cmd::Device(id) => {
                    refused = false;
                    if let Ok(p) = policy() {
                        let id = HSTRING::from(id);
                        for role in [eConsole, eMultimedia, eCommunications] {
                            let _ = p.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok();
                        }
                    }
                }
                Cmd::Watch(w) => (watch, refused) = (*w, false),
                _ => {}
            }
            let mut now = Sound { device: id, devices: devices(&e, eRender).unwrap_or_default(), inputs, input: input(&e), refused, ..Default::default() };
            now.input_off = blocked.is_some() && now.inputs.is_empty();
            now.input_muted = !mics.is_empty() && mics.iter().all(Mic::muted);
            // Whoever wakes one elsewhere means it.
            hush = now.input_muted || hush && mics.is_empty();
            if let Some(m) = mics.iter().find(|m| m.id == now.input) {
                now.input_volume = m.volume.GetMasterVolumeLevelScalar().unwrap_or(0.0);
            }
            if let Some((d, v, _)) = &open {
                now.volume = v.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                now.muted = v.GetMute().is_ok_and(|m| m.as_bool());
                if watch {
                    now.sessions = sessions(d);
                    if let Some((f, mask)) = format(&now.device) {
                        if able.as_ref().is_none_or(|a| a.0 != now.device || !a.1.contains(&f)) {
                            able = Some((now.device.clone(), formats(d, f, mask)));
                        }
                        now.format = Some(f);
                        now.formats = able.as_ref().map(|a| a.1.clone()).unwrap_or_default();
                    }
                }
            }
            if now != last {
                last = now.clone();
                post(now);
            }
            next = match kept.take() {
                Some(c) => c,
                None => match if watch { rx.recv_timeout(Duration::from_millis(900)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) => Cmd::Refresh,
                    Err(_) => break,
                },
            };
            // A dragged slider sends many values; only the latest matters.
            while let Ok(c) = rx.try_recv() {
                match (&next, &c) {
                    (_, Cmd::Refresh) => {}
                    (Cmd::Refresh, _) | (Cmd::Volume(_), Cmd::Volume(_)) | (Cmd::InputVolume(_), Cmd::InputVolume(_)) => next = c,
                    (Cmd::Session(a, _), Cmd::Session(b, _)) if a == b => next = c,
                    (Cmd::Step(a), Cmd::Step(b)) => next = Cmd::Step(a + b),
                    _ => {
                        kept = Some(c);
                        break;
                    }
                }
            }
        }
        let _ = e.UnregisterEndpointNotificationCallback(&on_device);
    });
    tx
}
pub const BANDS: usize = 5;
static LISTENING: AtomicU32 = AtomicU32::new(0);

/// Listen to what is being played and report how loud each band is, about 30 times a second.
/// Only the loudness leaves this function; the sound itself is thrown away.
pub fn listen(post: Post<[f32; BANDS]>) {
    let me = LISTENING.fetch_add(1, Relaxed) + 1;
    crate::util::thread("levels", move || {
        while LISTENING.load(Relaxed) == me {
            // The output may change or vanish; start over with whatever is there.
            let _ = capture(me, &post);
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}
pub fn stop_listening() {
    LISTENING.fetch_add(1, Relaxed);
}

const N: usize = 1024;
fn capture(me: u32, post: &Post<[f32; BANDS]>) -> Result<()> {
    unsafe {
        let d = enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (channels, rate, bits) = ((*f).nChannels as usize, (*f).nSamplesPerSec as f32, (*f).wBitsPerSample);
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None);
        CoTaskMemFree(Some(f as _));
        r?;
        // The shared mix is always 32-bit float.
        if bits != 32 || channels == 0 {
            return Ok(());
        }
        let cap: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        let mut ring = vec![0f32; N];
        let mut at = 0;
        let mut out = [0f32; BANDS];
        let mut quiet = 0;
        while LISTENING.load(Relaxed) == me {
            std::thread::sleep(Duration::from_millis(33));
            let mut any = false;
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
                for i in 0..n as usize {
                    let s = if silent { 0.0 } else { (0..channels).map(|k| *(p as *const f32).add(i * channels + k)).sum::<f32>() / channels as f32 };
                    ring[at] = s;
                    at = (at + 1) % N;
                }
                any |= n > 0 && !silent;
                cap.ReleaseBuffer(n)?;
            }
            let now = if any { bands(&ring, at, rate) } else { [0.0; BANDS] };
            for (o, n) in out.iter_mut().zip(now) {
                // Up at once, down gently.
                *o = if n > *o { *o + (n - *o) * 0.65 } else { *o * 0.80 + n * 0.20 };
            }
            quiet = if out.iter().all(|v| *v < 0.01) { quiet + 1 } else { 0 };
            if quiet < 4 {
                post(out);
            }
        }
        c.Stop()
    }
}

/// Loudness of five bands, 0–1, from the last `N` samples.
fn bands(ring: &[f32], at: usize, rate: f32) -> [f32; BANDS] {
    let mut re: Vec<f32> = (0..N).map(|i| ring[(at + i) % N] * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos())).collect();
    let mut im = vec![0f32; N];
    fft(&mut re, &mut im);
    const EDGES: [f32; BANDS + 1] = [50.0, 160.0, 400.0, 1000.0, 3000.0, 10000.0];
    std::array::from_fn(|b| {
        let i = |hz: f32| ((hz * N as f32 / rate) as usize).clamp(1, N / 2 - 1);
        let (lo, hi) = (i(EDGES[b]), i(EDGES[b + 1]).max(i(EDGES[b]) + 1));
        let peak = (lo..hi).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max) / (N as f32 / 4.0);
        // Music gets quieter towards the treble; lift it so that all bars dance.
        let db = 20.0 * (peak * (1.0 + b as f32 * 0.9)).max(1e-6).log10();
        ((db + 52.0) / 46.0).clamp(0.0, 1.0)
    })
}
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-std::f32::consts::TAU / len as f32).sin_cos();
        for s in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in s..s + len / 2 {
                let m = k + len / 2;
                let (tr, ti) = (re[m] * cr - im[m] * ci, re[m] * ci + im[m] * cr);
                (re[m], im[m]) = (re[k] - tr, im[k] - ti);
                re[k] += tr;
                im[k] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_rate_brings_a_depth_it_can_do() {
        let f = |rate, bits| Format { rate, bits, channels: 2 };
        let all = [f(48_000, 16), f(48_000, 24), f(192_000, 16)];
        assert_eq!(closest(&all, 48_000, 24), Some(f(48_000, 24)));
        assert_eq!(closest(&all, 192_000, 24), Some(f(192_000, 16)));
        assert_eq!(closest(&all, 96_000, 24), None);
        assert_eq!(f(48_000, 24).bitrate(), 2304);
    }
    #[test]
    fn formats_say_how_long_they_are() {
        let w = wave(Format { rate: 48_000, bits: 24, channels: 2 }, 32, 3, KSDATAFORMAT_SUBTYPE_PCM);
        let (block, second, extra) = (w.Format.nBlockAlign, w.Format.nAvgBytesPerSec, w.Format.cbSize);
        assert_eq!((block, second, extra), (8, 384_000, 22));
    }
    #[test]
    fn what_was_silent_before_stays_silent() {
        let ours = ["a".to_string()];
        assert_eq!(wake(&["a", "b", "c"], &ours, "c"), [true, false, true]);
        assert_eq!(wake(&["a", "b"], &[], "a"), [true, true], "silenced by somebody else, or before a restart");
    }
    #[test]
    fn a_tone_lights_up_its_band() {
        for (hz, band) in [(90.0, 0), (250.0, 1), (700.0, 2), (2000.0, 3), (6000.0, 4)] {
            let ring: Vec<f32> = (0..N).map(|i| (std::f32::consts::TAU * hz * i as f32 / 48000.0).sin() * 0.5).collect();
            let b = bands(&ring, 0, 48000.0);
            let top = (0..BANDS).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap();
            assert_eq!(top, band, "{hz} Hz: {b:?}");
        }
        assert_eq!(bands(&vec![0.0; N], 0, 48000.0), [0.0; BANDS]);
    }
    #[test]
    fn what_was_switched_off_is_remembered() {
        let b = Blocked { usual: ["a".into(), String::new(), "b".into()], ids: vec!["a".into(), "b".into()] };
        assert_eq!(Blocked::parse(&b.text()), Some(b));
        assert_eq!(Blocked::parse(""), None);
        assert_eq!(Blocked::parse("a\n\n\n"), None, "nothing is off");
    }
}
