//! Plays the calming sounds: those `smooth_core::calm` makes, and files, over and over. They come and go softly.
use crate::Post;
use smooth_core::calm::{Maker, RATE};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::Uri;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::*;

pub enum Cmd {
    Play(Source),
    /// 0–1, as on the slider.
    Volume(f32),
    /// Fade out in this time.
    Stop(Duration),
}
pub enum Source {
    Made(Maker),
    File(PathBuf),
}
/// Fading takes a while, but not so long that a click seems to have done nothing.
const COME: Duration = Duration::from_millis(2500);
pub const GO: Duration = Duration::from_millis(700);

/// `failed` is called when a sound cannot be played.
pub fn start(failed: Post<()>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("calm", move || run(&rx, &failed));
    tx
}

struct Speaker {
    client: IAudioClient,
    out: IAudioRenderClient,
    size: u32,
    id: String,
}
impl Drop for Speaker {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}
fn device() -> Result<(IMMDevice, String)> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let id = crate::util::take(d.GetId()?);
        Ok((d, id))
    }
}
impl Speaker {
    fn new() -> Result<Self> {
        let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        unsafe {
            let (d, id) = device()?;
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 2_000_000, 0, &f, None)?;
            let (size, out) = (client.GetBufferSize()?, client.GetService()?);
            client.Start()?;
            Ok(Self { client, out, size, id })
        }
    }
    /// Fill what has been played; the loudness glides from one value to the other meanwhile.
    fn fill(&self, m: &mut Maker, from: f32, to: f32) -> Result<()> {
        unsafe {
            let n = self.size - self.client.GetCurrentPadding()?.min(self.size);
            if n == 0 {
                return Ok(());
            }
            let p = self.out.GetBuffer(n)?;
            let all = std::slice::from_raw_parts_mut(p as *mut f32, n as usize * 2);
            for (i, s) in all.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let k = from + (to - from) * (i + 1) as f32 / n as f32;
                *s = m.sample().map(|v| v * k);
            }
            self.out.ReleaseBuffer(n, 0)
        }
    }
}
/// A player that keeps out of the media controls: those belong to the music of the user.
pub(crate) fn player() -> Result<MediaPlayer> {
    let p = MediaPlayer::new()?;
    p.CommandManager()?.SetIsEnabled(false)?;
    Ok(p)
}
struct Closing(MediaPlayer);
impl Drop for Closing {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}
enum Playing {
    Made(Maker, Option<Speaker>, Instant),
    File(Closing),
}
fn open(s: Source) -> Result<Playing> {
    match s {
        Source::Made(m) => Ok(Playing::Made(m, Some(Speaker::new()?), Instant::now())),
        Source::File(p) => {
            let m = Closing(player()?);
            m.0.SetIsLoopingEnabled(true)?;
            m.0.SetVolume(0.0)?;
            m.0.SetSource(&MediaSource::CreateFromUri(&Uri::CreateUri(&HSTRING::from(address(&p)))?)?)?;
            m.0.Play()?;
            Ok(Playing::File(m))
        }
    }
}
/// `file:///C:/a%20b.mp3`; names may hold signs that mean something in an address.
pub fn address(p: &std::path::Path) -> String {
    let mut s = String::from("file:///");
    for b in p.to_string_lossy().replace('\\', "/").bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'-' | b'_' => s.push(b as char),
            _ => s += &format!("%{b:02X}"),
        }
    }
    s
}

fn run(rx: &Receiver<Cmd>, failed: &Post<()>) {
    // How loud it is now and is to be, before the slider; and how long the way takes.
    let (mut now, mut to, mut time) = (0.0f32, 0.0f32, COME);
    let (mut volume, mut last) = (0.3f32, 0.0f32);
    let mut playing = None::<Playing>;
    let mut next = None::<Source>;
    let mut at = Instant::now();
    loop {
        // Nothing to do costs nothing.
        let mut cmd = if playing.is_none() && next.is_none() {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            }
        } else {
            match rx.recv_timeout(Duration::from_millis(30)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        while let Some(c) = cmd {
            match c {
                Cmd::Play(s) => (next, to, time) = (Some(s), 0.0, GO),
                Cmd::Volume(v) => volume = v.clamp(0.0, 1.0),
                Cmd::Stop(t) => (next, to, time) = (None, 0.0, t),
            }
            cmd = rx.try_recv().ok();
        }
        let step = at.elapsed().as_secs_f32().min(0.2) / time.as_secs_f32().max(0.05);
        at = Instant::now();
        now = if to > now { (now + step).min(to) } else { (now - step).max(to) };
        if now <= 0.0 && to <= 0.0 {
            playing = None;
            if let Some(s) = next.take() {
                match open(s) {
                    Ok(p) => (playing, to, time, last) = (Some(p), 1.0, COME, 0.0),
                    Err(e) => {
                        crate::log::error(format!("a calming sound cannot be played: {e}"));
                        failed(());
                    }
                }
            }
        }
        // The ear hears loudness in steps of its own.
        let loud = now * volume * volume;
        match &mut playing {
            Some(Playing::Made(m, speaker, looked)) => {
                if looked.elapsed() > Duration::from_secs(2) {
                    *looked = Instant::now();
                    // Headphones were put in, or taken out.
                    if speaker.as_ref().is_none_or(|s| device().is_ok_and(|d| d.1 != s.id)) {
                        *speaker = Speaker::new().ok();
                    }
                }
                if speaker.as_ref().is_some_and(|s| s.fill(m, last, loud).is_err()) {
                    *speaker = None;
                }
            }
            Some(Playing::File(p)) => {
                let wrong = p.0.PlaybackSession().and_then(|s| s.PlaybackState()).is_err();
                if wrong || p.0.SetVolume(loud as f64).is_err() || broken(&p.0) {
                    crate::log::error("a file with a calming sound cannot be played");
                    (playing, now, to) = (None, 0.0, 0.0);
                    failed(());
                }
            }
            None => {}
        }
        last = loud;
    }
}
/// A file that is not what its name says never opens.
fn broken(p: &MediaPlayer) -> bool {
    let state = || p.Source()?.cast::<MediaSource>()?.State();
    state().is_ok_and(|s| s == windows::Media::Core::MediaSourceState::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        assert_eq!(address(std::path::Path::new(r"C:\Whale #1 ż.mp3")), "file:///C:/Whale%20%231%20%C5%BC.mp3");
    }
}
