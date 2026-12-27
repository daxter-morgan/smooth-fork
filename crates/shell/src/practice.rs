//! Behind the meditation and the language island: what plays, until when, and what is said.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::calm::{playable, Maker, Sound};
use smooth_core::config::Island;
use smooth_core::tongue;
use smooth_platform::{calm, speak, util};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Where the user puts sounds of their own.
pub fn folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").filter(|_| std::env::var_os("SMOOTH_HOME").is_none());
    home.map_or_else(|| util::data_dir().join("sounds"), |h| PathBuf::from(h).join("Smooth Sounds"))
}
fn files() -> Vec<String> {
    let all = std::fs::read_dir(folder()).into_iter().flatten().flatten();
    let mut v: Vec<String> = all.filter_map(|f| f.file_name().into_string().ok()).filter(|n| playable(n)).take(200).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

impl App {
    pub fn open_calm(&mut self) {
        // The folder is there before anyone looks for it.
        let _ = std::fs::create_dir_all(folder());
        self.st.calm.files = files();
        self.dirty |= topic::CALM;
    }
    fn calm_send(&mut self, c: calm::Cmd) {
        let failed = self.link.post(Msg::CalmFailed);
        let _ = self.calm.get_or_insert_with(|| calm::start(failed)).send(c);
    }
    pub fn calming(&mut self, what: Calming) {
        match what {
            Calming::Play(s) => {
                let key = s.key();
                let source = match Maker::new(&s) {
                    Some(m) => calm::Source::Made(m),
                    None => match &s {
                        Sound::File(f) => calm::Source::File(folder().join(f)),
                        _ => return,
                    },
                };
                self.calm_send(calm::Cmd::Volume(self.st.cfg.calm.volume));
                self.calm_send(calm::Cmd::Play(source));
                (self.st.calm.on, self.st.calm.failed) = (Some(s), false);
                self.set(|c| c.calm.sound = key);
                self.calm_until();
            }
            Calming::Toggle => match self.st.calm.on {
                Some(_) => self.calm_stop(calm::GO),
                None => self.calming(Calming::Play(Sound::parse(&self.st.cfg.calm.sound).unwrap_or(Sound::Ocean))),
            },
            Calming::Minutes(n) => {
                self.set(|c| c.calm.minutes = n);
                self.calm_until();
            }
            Calming::Folder => {
                let _ = std::fs::create_dir_all(folder());
                util::open(&folder().to_string_lossy());
            }
        }
        self.dirty |= topic::CALM;
    }
    pub fn calm_volume(&mut self, v: f32) {
        self.set(|c| c.calm.volume = v);
        if self.st.calm.on.is_some() {
            self.calm_send(calm::Cmd::Volume(v));
        }
        self.dirty |= topic::CALM;
    }
    /// Count from now: whoever changes the time means what is still to come.
    fn calm_until(&mut self) {
        self.cancel(Tick::Calm);
        let n = self.st.cfg.calm.minutes;
        self.st.calm.until = None;
        if n > 0 && self.st.calm.on.is_some() {
            self.st.calm.until = Some(Instant::now() + Duration::from_secs(n as u64 * 60));
            self.after(Tick::Calm, n as u64 * 60_000);
        }
    }
    fn calm_stop(&mut self, time: Duration) {
        self.cancel(Tick::Calm);
        self.calm_send(calm::Cmd::Stop(time));
        (self.st.calm.on, self.st.calm.until) = (None, None);
        self.dirty |= topic::CALM;
    }
    /// The time is up. Nobody is to be startled by the silence.
    pub fn calm_over(&mut self) {
        if self.st.calm.on.is_some() {
            self.calm_stop(Duration::from_secs(8));
        }
    }
    pub fn calm_failed(&mut self) {
        self.cancel(Tick::Calm);
        (self.st.calm.on, self.st.calm.until, self.st.calm.failed) = (None, None, true);
        self.dirty |= topic::CALM;
    }

    /// Voices can be added at any time in the settings of Windows.
    pub fn look_for_voices(&self) {
        let post = self.link.post(Msg::Voices);
        util::thread("voices", move || post(speak::voices()));
    }
    pub fn lesson(&mut self, what: Lesson) {
        match what {
            Lesson::Learn(l) => {
                self.set(|c| c.language.learn = l.into());
                self.st.tongue.step = 0;
                self.look_for_voices();
            }
            Lesson::Step(n) => self.st.tongue.step += n,
            Lesson::Say(slow) => self.say_phrase(slow),
        }
        self.dirty |= topic::TONGUE;
    }
    fn say_phrase(&mut self, slow: bool) {
        let language = self.st.cfg.language.learn.clone();
        let Some(p) = self.st.phrase().filter(|_| speak::can(&self.st.tongue.voices, &language)) else { return };
        let _ = self.speech.get_or_insert_with(speak::start).send(speak::Line { text: p.text.into(), language, slow });
    }
    /// Once a minute: is there a new sentence, and is it to be read aloud?
    pub fn next_phrase(&mut self) {
        let turn = tongue::turn(self.st.now, self.st.cfg.language.every);
        if self.st.tongue.last.is_none() && !self.st.cfg.language.learn.is_empty() {
            self.look_for_voices();
        }
        let new = self.st.tongue.last.replace(turn).is_some_and(|t| t != turn);
        // Nor does it talk into the quiet of a meditation.
        if new && self.st.cfg.language.aloud && self.st.cfg.bar.order.contains(&Island::Language) && self.st.calm.on.is_none() && !self.not_now() && util::idle_seconds() < 180 {
            self.say_phrase(false);
        }
    }
}
