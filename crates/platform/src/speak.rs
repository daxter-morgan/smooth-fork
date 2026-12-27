//! Reads a sentence aloud with one of the voices of Windows. They live on this computer.
use std::sync::mpsc::{channel, Sender};
use windows::core::*;
use windows::Media::Core::MediaSource;
use windows::Media::SpeechSynthesis::*;

pub struct Line {
    pub text: String,
    /// `es`, `ja`…
    pub language: String,
    pub slow: bool,
}
/// `pt-BR` speaks `pt`.
fn speaks(voice: &str, language: &str) -> bool {
    voice.split('-').next().is_some_and(|v| v.eq_ignore_ascii_case(language))
}
/// The languages there are voices for, like `en-US`.
pub fn voices() -> Vec<String> {
    let all = || -> Result<Vec<String>> { SpeechSynthesizer::AllVoices()?.into_iter().map(|v| Ok(v.Language()?.to_string())).collect() };
    all().unwrap_or_default()
}
pub fn can(voices: &[String], language: &str) -> bool {
    voices.iter().any(|v| speaks(v, language))
}

/// The sound of a line, as a file. Fails if nobody speaks the language: a wrong accent teaches the wrong thing.
pub fn sound(l: &Line) -> Result<SpeechSynthesisStream> {
    let voice = SpeechSynthesizer::AllVoices()?.into_iter().find(|v| v.Language().is_ok_and(|x| speaks(&x.to_string(), &l.language)));
    let voice = voice.ok_or_else(|| Error::new(windows::Win32::Foundation::ERROR_NOT_FOUND.to_hresult(), "no voice for this language"))?;
    let s = SpeechSynthesizer::new()?;
    s.SetVoice(&voice)?;
    if l.slow {
        s.Options()?.SetSpeakingRate(0.65)?;
    }
    s.SynthesizeTextToStreamAsync(&HSTRING::from(&l.text))?.join()
}
/// Says what it is sent. Something new interrupts what is being said.
pub fn start() -> Sender<Line> {
    let (tx, rx) = channel::<Line>();
    crate::util::thread("speech", move || {
        let mut player = None;
        while let Ok(mut l) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                l = newer;
            }
            let say = || -> Result<_> {
                let s = sound(&l)?;
                let p = crate::calm::player()?;
                p.SetSource(&MediaSource::CreateFromStream(&s, &s.ContentType()?)?)?;
                p.Play()?;
                Ok(p)
            };
            if let Some(p) = player.replace(say()) {
                let _ = p.and_then(|p: windows::Media::Playback::MediaPlayer| p.Close());
            }
            if let Some(Err(e)) = &player {
                crate::log::error(format!("a sentence cannot be read aloud: {e}"));
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_with_the_right_voice() {
        let v = ["en-US".to_string(), "pt-BR".to_string()];
        assert!(can(&v, "en") && can(&v, "pt"));
        assert!(!can(&v, "es") && !can(&v, "e") && !can(&v, ""));
    }
}
