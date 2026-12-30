//! What may speak up, how, and what it sounds like.
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// Who or what a message comes from. Each kind has a rule of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Notice {
    /// "Copied" and the like.
    Done,
    /// Something the user wanted did not work.
    Trouble,
    Programs,
    Codes,
    Agents,
    Timer,
    Wellness,
    Events,
    /// Live channels and new videos.
    Live,
    Services,
    Limits,
    Updates,
}
impl Notice {
    pub const ALL: [Notice; 12] = [
        Notice::Programs,
        Notice::Codes,
        Notice::Done,
        Notice::Trouble,
        Notice::Timer,
        Notice::Events,
        Notice::Wellness,
        Notice::Live,
        Notice::Services,
        Notice::Limits,
        Notice::Agents,
        Notice::Updates,
    ];
    /// The rule as long as the user has not made one.
    pub fn usual(self) -> Rule {
        // An answer to a click is no disturbance.
        Rule { pop: true, sound: self == Notice::Timer, always: matches!(self, Notice::Done | Notice::Trouble) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    /// It shows on the bar.
    pub pop: bool,
    pub sound: bool,
    /// Also while the user wants quiet.
    pub always: bool,
}
impl Default for Rule {
    fn default() -> Self {
        Rule { pop: true, sound: false, always: false }
    }
}
impl Rule {
    /// What is left of it right now.
    pub fn now(self, quiet: bool) -> Rule {
        let may = !quiet || self.always;
        Rule { pop: self.pop && may, sound: self.sound && may, always: self.always }
    }
}

/// Whether a minute of the day lies in the quiet hours, which may go past midnight.
pub fn within(minute: u16, from: u16, to: u16) -> bool {
    if from <= to {
        (from..to).contains(&minute)
    } else {
        minute >= from || minute < to
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Chime {
    #[default]
    Soft,
    Bell,
    Drop,
    Tick,
}
impl Chime {
    /// Frequency, start, how fast it fades, how loud.
    fn notes(self) -> &'static [(f32, f32, f32, f32)] {
        match self {
            Chime::Soft => &[(587.3, 0.0, 7.0, 0.5), (880.0, 0.12, 6.0, 0.5)],
            Chime::Bell => &[(1046.5, 0.0, 5.0, 0.5), (2093.0, 0.0, 8.0, 0.2), (3150.0, 0.0, 14.0, 0.12)],
            Chime::Drop => &[(988.0, 0.0, 12.0, 0.5), (659.3, 0.09, 9.0, 0.5)],
            Chime::Tick => &[(1318.5, 0.0, 45.0, 0.7)],
        }
    }
    /// A WAV file. `volume`: 0 to 1.
    pub fn wav(self, volume: f32) -> Vec<u8> {
        const RATE: u32 = 44100;
        let long = if self == Chime::Tick { 0.18 } else { 0.9 };
        let n = (RATE as f32 * long) as u32;
        let loud = volume.clamp(0.0, 1.0).powi(2);
        let mut out = Vec::with_capacity(44 + n as usize * 2);
        out.extend(b"RIFF");
        out.extend((36 + n * 2).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend([1u16, 1].into_iter().flat_map(u16::to_le_bytes));
        out.extend([RATE, RATE * 2].into_iter().flat_map(u32::to_le_bytes));
        out.extend([2u16, 16].into_iter().flat_map(u16::to_le_bytes));
        out.extend(b"data");
        out.extend((n * 2).to_le_bytes());
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let v: f32 = self
                .notes()
                .iter()
                .filter(|n| t >= n.1)
                .map(|(f, at, fade, amp)| {
                    let t = t - at;
                    // Neither the start nor the end may click.
                    (t * f * TAU).sin() * amp * (-t * fade).exp() * (t / 0.004).min(1.0)
                })
                .sum();
            let end = ((long - t) / 0.03).min(1.0);
            out.extend((((v * end * loud).clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quiet_hours_go_past_midnight() {
        let night = |m| within(m, 22 * 60, 7 * 60);
        assert!(night(22 * 60) && night(0) && night(6 * 60 + 59) && !night(7 * 60) && !night(12 * 60));
        assert!(within(780, 720, 840) && !within(840, 720, 840));
        assert!(!within(600, 600, 600), "no hours at all");
    }
    #[test]
    fn quiet_leaves_only_what_was_allowed() {
        for n in Notice::ALL {
            let r = n.usual();
            assert_eq!(r.now(false), r);
            assert_eq!(r.now(true).pop, matches!(n, Notice::Done | Notice::Trouble), "{n:?}");
            assert!(!r.now(true).sound);
        }
        assert_eq!(Rule { pop: false, sound: true, always: true }.now(true), Rule { pop: false, sound: true, always: true });
    }
    #[test]
    fn chimes_are_sounds_that_end_softly() {
        for c in [Chime::Soft, Chime::Bell, Chime::Drop, Chime::Tick] {
            let peak = |v: f32| c.wav(v)[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap();
            assert!(peak(1.0) > 8000 && peak(0.3) < peak(1.0) / 5 && peak(0.0) == 0, "{c:?}");
            let w = c.wav(1.0);
            assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
            assert!(w[w.len() - 8..].chunks(2).all(|b| i16::from_le_bytes([b[0], b[1]]).abs() < 60), "{c:?} clicks");
        }
    }
}
