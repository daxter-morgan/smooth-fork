//! Voice notes: from the microphone to a file, and from the file to text. Windows does the listening, on this
//! computer; nothing is sent anywhere.
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Speech::*;
use windows::Win32::System::Com::*;

/// Enough for speech, and what the recogniser likes: 16-bit mono.
pub const RATE: u32 = 16_000;
const HEAD: u32 = 44;
/// Whoever forgets to stop does not fill the disk.
pub const LONGEST: Duration = Duration::from_secs(30 * 60);

fn format() -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 }
}
fn header(data: u32) -> Vec<u8> {
    let mut h = Vec::with_capacity(HEAD as usize);
    h.extend(b"RIFF");
    h.extend((data + HEAD - 8).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend(1u16.to_le_bytes());
    h.extend(1u16.to_le_bytes());
    h.extend(RATE.to_le_bytes());
    h.extend((RATE * 2).to_le_bytes());
    h.extend(2u16.to_le_bytes());
    h.extend(16u16.to_le_bytes());
    h.extend(b"data");
    h.extend(data.to_le_bytes());
    h
}
/// How long one of our recordings is, in seconds.
pub fn length(path: &Path) -> i64 {
    std::fs::metadata(path).map_or(0, |m| m.len().saturating_sub(HEAD as u64) as i64 / (RATE as i64 * 2))
}

/// Whether one of our recordings has any sound in it, and not only the hum of the microphone.
pub fn anything(path: &Path) -> bool {
    let Ok(b) = std::fs::read(path) else { return false };
    let samples = b.get(HEAD as usize..).unwrap_or(&[]).as_chunks::<2>().0;
    // A tenth of a second at a time: one click is not a voice, and a short word is not lost in a long silence.
    samples.chunks(RATE as usize / 10).any(|c| {
        let loud = c.iter().map(|s| (i16::from_le_bytes(*s) as f64).powi(2)).sum::<f64>() / c.len() as f64;
        loud.sqrt() > 60.0
    })
}

/// Closes and stops what was started, however it ends.
struct Running(IAudioClient);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Stop() };
    }
}
/// The microphone in use, ready but not listening yet.
fn microphone() -> Result<(IAudioClient, IAudioCaptureClient)> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = all.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)?;
        // Windows turns whatever the microphone gives into this.
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 10_000_000, 0, &format(), None)?;
        let input = client.GetService()?;
        Ok((client, input))
    }
}
/// Whether there is one that takes our format. Nothing is recorded.
pub fn ready() -> Result<()> {
    microphone().map(|_| ())
}
/// Write down what the microphone hears until `stop`, and tell how loud it is, 0–1. What is on the disk can be
/// played at any moment, so that a crash costs a second at most.
pub fn record(path: &Path, stop: &AtomicBool, level: impl Fn(f32)) -> std::io::Result<()> {
    unsafe {
        let (client, input) = microphone()?;
        client.Start()?;
        let _running = Running(client);
        let mut out = BufWriter::new(File::options().write(true).create_new(true).open(path)?);
        out.write_all(&header(0))?;
        let (start, mut told, mut size) = (Instant::now(), Instant::now(), 0u32);
        let mut top = 0.0f32;
        let finish = |out: &mut BufWriter<File>, size: u32| -> std::io::Result<()> {
            out.seek(SeekFrom::Start(0))?;
            out.write_all(&header(size))?;
            out.seek(SeekFrom::End(0))?;
            out.flush()
        };
        let mut heard = || -> std::io::Result<()> {
            let mut kept = Instant::now();
            while !stop.load(Relaxed) && start.elapsed() < LONGEST {
                std::thread::sleep(Duration::from_millis(30));
                while input.GetNextPacketSize()? > 0 {
                    let (mut data, mut n, mut flags) = (std::ptr::null_mut(), 0, 0);
                    input.GetBuffer(&mut data, &mut n, &mut flags, None, None)?;
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                    let bytes = if silent { vec![0; n as usize * 2] } else { std::slice::from_raw_parts(data, n as usize * 2).to_vec() };
                    input.ReleaseBuffer(n)?;
                    top = bytes.as_chunks::<2>().0.iter().map(|b| (i16::from_le_bytes(*b) as f32 / 32768.0).abs()).fold(top, f32::max);
                    out.write_all(&bytes)?;
                    size += bytes.len() as u32;
                }
                if told.elapsed() > Duration::from_millis(200) {
                    level(std::mem::take(&mut top));
                    told = Instant::now();
                }
                if kept.elapsed() > Duration::from_secs(1) {
                    finish(&mut out, size)?;
                    kept = Instant::now();
                }
            }
            Ok(())
        };
        // Also when the microphone was pulled out: what it said until then stays.
        let end = heard();
        finish(&mut out, size)?;
        if size == 0 {
            end?;
        }
        Ok(())
    }
}

/// Play one of our recordings; `None` stops it.
pub fn play(path: Option<&Path>) -> bool {
    unsafe {
        match path {
            Some(p) => PlaySoundW(&HSTRING::from(p), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT),
            None => PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)),
        }
        .as_bool()
    }
}

/// A short sound of our own. It takes the place of the one before.
pub fn chime(wav: Vec<u8>) -> bool {
    // Windows reads it while it plays, so it stays until the next one.
    static NOW: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(vec![]);
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    play(None);
    *now = wav;
    unsafe { PlaySoundW(PCWSTR(now.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) }.as_bool()
}

/// A sound that is in memory for good, as a WAV file.
pub fn play_now(wav: &'static [u8]) -> bool {
    unsafe { PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) }.as_bool()
}

/// The recognisers of Windows for the language of the user. There is a newer kind too, but it works only for
/// Windows itself.
pub fn recognisers() -> Vec<ISpObjectToken> {
    let language = unsafe { windows::Win32::Globalization::GetUserDefaultLangID() };
    let found = || -> Result<Vec<ISpObjectToken>> {
        unsafe {
            let c: ISpObjectTokenCategory = CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
            c.SetId(w!(r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Recognizers"), false)?;
            let e = c.EnumTokens(&HSTRING::from(format!("Language={language:x}")), None)?;
            let mut n = 0;
            e.GetCount(&mut n)?;
            (0..n).map(|i| e.Item(i)).collect()
        }
    };
    found().unwrap_or_default()
}
/// Whether Windows can write down the language of the user.
pub fn can_transcribe() -> bool {
    !recognisers().is_empty()
}

/// What is said in a recording. Takes a while, so not on the thread of the interface.
pub fn transcribe(path: &Path) -> Result<String> {
    let mut last = Error::from(SPERR_NOT_FOUND);
    for t in recognisers() {
        match with(&t, path) {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    Err(last)
}
/// `SPDFID_WaveFormatEx` and `SP_GETWHOLEPHRASE`, which the bindings leave out.
const WAVE: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
const ALL: u32 = u32::MAX;
const SPERR_NOT_FOUND: HRESULT = HRESULT(0x8004503Au32 as i32);
/// `SPFEI` of the header: a flag for an event, and two that must always be there.
const fn interest(e: SPEVENTENUM) -> u64 {
    1 << e.0 | 1 << SPEI_RESERVED1.0 | 1 << SPEI_RESERVED2.0
}
pub fn with(token: &ISpObjectToken, path: &Path) -> Result<String> {
    unsafe {
        let r: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL)?;
        r.SetRecognizer(token)?;
        let s: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
        s.BindToFile(&HSTRING::from(path), SPFM_OPEN_READONLY, Some(&WAVE), Some(&format()), 0)?;
        r.SetInput(&s, true)?;
        let cx = r.CreateRecoContext()?;
        cx.SetNotifyWin32Event()?;
        let what = interest(SPEI_RECOGNITION) | interest(SPEI_END_SR_STREAM);
        cx.SetInterest(what, what)?;
        let g = cx.CreateGrammar(0)?;
        g.LoadDictation(PCWSTR::null(), SPLO_STATIC)?;
        g.SetDictationState(SPRS_ACTIVE)?;
        let (mut said, limit) = (vec![], Instant::now() + LONGEST);
        while Instant::now() < limit {
            let _ = cx.WaitForNotifyEvent(1000);
            loop {
                let (mut e, mut n) = (SPEVENT::default(), 0);
                if cx.GetEvents(1, &mut e, &mut n).is_err() || n == 0 {
                    break;
                }
                let id = SPEVENTENUM(e._bitfield & 0xffff);
                if id == SPEI_RECOGNITION {
                    // The event owns its result, and this takes it over.
                    let result: ISpRecoResult = ISpRecoResult::from_raw(e.lParam.0 as _);
                    let mut text = PWSTR::null();
                    if result.GetText(ALL, ALL, true, &mut text, None).is_ok() {
                        said.push(crate::util::take(text).trim().to_string());
                    }
                } else if id == SPEI_END_SR_STREAM {
                    let _ = g.SetDictationState(SPRS_INACTIVE);
                    let _ = s.Close();
                    return Ok(said.join(" "));
                }
            }
        }
        Err(Error::from(ERROR_TIMEOUT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_header_says_how_long_it_is() {
        let p = std::env::temp_dir().join(format!("smooth-voice-{}.wav", std::process::id()));
        let data = vec![0u8; RATE as usize * 2 * 3];
        std::fs::write(&p, [header(data.len() as u32), data].concat()).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(length(&p), 3);
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize, b.len() - 8);
        assert_eq!((&b[36..40], u32::from_le_bytes(b[40..44].try_into().unwrap()) as usize), (&b"data"[..], b.len() - 44));
        let _ = std::fs::remove_file(p);
    }
    #[test]
    fn a_hum_is_not_a_voice() {
        let p = std::env::temp_dir().join(format!("smooth-hum-{}.wav", std::process::id()));
        let write = |loud: i16| {
            let hum = (0..RATE as i32).map(|i| if i % 2 == 0 { 30 } else { -30 });
            let word = (0..RATE as i32 / 5).map(|i| if i / 40 % 2 == 0 { loud } else { -loud });
            let data: Vec<u8> = hum.chain(word.map(i32::from)).flat_map(|s| (s as i16).to_le_bytes()).collect();
            std::fs::write(&p, [header(data.len() as u32), data].concat()).unwrap();
            anything(&p)
        };
        assert_eq!((write(30), write(400)), (false, true));
        let _ = std::fs::remove_file(&p);
        assert!(!anything(&p));
    }
}
