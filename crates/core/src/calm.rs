//! Sounds to sit still with. Tones, noises and waves are made here, one sample after another, so they never
//! repeat and never end; everything else is a file of the user.
use std::f32::consts::TAU;

pub const RATE: f32 = 48_000.0;
/// Those people ask for, in hertz.
pub const TONES: [u32; 12] = [40, 110, 174, 285, 396, 417, 432, 528, 639, 741, 852, 963];
/// Files Windows can play.
const KINDS: [&str; 8] = ["mp3", "wav", "flac", "m4a", "aac", "wma", "ogg", "opus"];

#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    Tone(u32),
    White,
    Pink,
    Brown,
    Ocean,
    Rain,
    /// Its name in the folder of sounds.
    File(String),
}
impl Sound {
    pub const NOISES: [Sound; 5] = [Sound::White, Sound::Pink, Sound::Brown, Sound::Ocean, Sound::Rain];
    /// As it is written in the settings.
    pub fn key(&self) -> String {
        match self {
            Sound::Tone(hz) => format!("tone:{hz}"),
            Sound::File(f) => format!("file:{f}"),
            s => format!("{s:?}").to_lowercase(),
        }
    }
    pub fn parse(s: &str) -> Option<Sound> {
        match s.split_once(':') {
            Some(("tone", hz)) => hz.parse().ok().filter(|h| (20..=2000).contains(h)).map(Sound::Tone),
            // Never anything outside of the folder.
            Some(("file", f)) => playable(f).then(|| Sound::File(f.into())),
            _ => Sound::NOISES.into_iter().find(|n| n.key() == s),
        }
    }
}
pub fn playable(name: &str) -> bool {
    let kind = name.rsplit_once('.').map(|x| x.1.to_lowercase());
    !name.contains(['/', '\\', ':']) && kind.is_some_and(|k| KINDS.contains(&k.as_str()))
}

#[derive(Clone, Default)]
struct Ear {
    pink: [f32; 7],
    brown: f32,
    low: f32,
    drop: f32,
}
/// Makes one of the sounds. Every ear hears its own noise, which is what makes it wide.
pub struct Maker {
    sound: Sound,
    seed: u32,
    time: f64,
    ears: [Ear; 2],
}
impl Maker {
    /// Nothing for a file: that is played, not made.
    pub fn new(sound: &Sound) -> Option<Self> {
        let made = !matches!(sound, Sound::File(_));
        made.then(|| Self { sound: sound.clone(), seed: 0x9e37_79b9, time: 0.0, ears: Default::default() })
    }
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
    pub fn sample(&mut self) -> [f32; 2] {
        self.time += 1.0 / RATE as f64;
        let t = self.time;
        if let Sound::Tone(hz) = self.sound {
            let v = ((t * hz as f64).fract() as f32 * TAU).sin() * 0.25;
            return [v, v];
        }
        // A wave comes in quickly and runs out slowly; two of different length never meet in the same way.
        let swell = |every: f64| {
            let x = (t / every).fract() as f32;
            if x < 0.35 {
                (x / 0.35).powi(2)
            } else {
                (1.0 - (x - 0.35) / 0.65).powf(1.6)
            }
        };
        let wave = 0.18 + 0.55 * swell(9.7) + 0.35 * swell(14.3);
        [0, 1].map(|i| {
            let (w, luck) = (self.random(), self.random());
            let e = &mut self.ears[i];
            // Paul Kellet's filter: the same power in every octave.
            const P: [(f32, f32); 6] = [(0.99886, 0.0555179), (0.99332, 0.0750759), (0.969, 0.153852), (0.8665, 0.3104856), (0.55, 0.5329522), (-0.7616, -0.016898)];
            let mut pink = e.pink[6] + w * 0.5362;
            for (s, (keep, add)) in e.pink.iter_mut().zip(P) {
                *s = *s * keep + w * add;
                pink += *s;
            }
            e.pink[6] = w * 0.115926;
            e.brown = (e.brown + 0.02 * w) / 1.02;
            match self.sound {
                Sound::White => w * 0.2,
                Sound::Pink => pink * 0.075,
                Sound::Brown => e.brown * 2.2,
                Sound::Ocean => {
                    // The more of a wave there is, the brighter it hisses.
                    e.low += (pink * 0.1 - e.low) * (0.05 + 0.3 * wave.min(1.0));
                    (e.low + e.brown * 0.8) * wave
                }
                _ => {
                    // A steady hiss without the depths, and single drops in it.
                    e.low += (pink - e.low) * 0.06;
                    if luck > 0.9994 {
                        e.drop = 0.12 + 0.25 * w.abs();
                    }
                    e.drop *= 0.9965;
                    (pink - e.low) * 0.05 + w * e.drop
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn take(s: &Sound, secs: usize) -> Vec<f32> {
        let mut m = Maker::new(s).unwrap();
        (0..secs * RATE as usize).map(|_| m.sample()[0]).collect()
    }
    /// How strong one frequency is.
    fn power(v: &[f32], hz: f32) -> f32 {
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for (i, x) in v.iter().enumerate() {
            let (s, c) = ((i as f64 / RATE as f64 * hz as f64).fract() * std::f64::consts::TAU).sin_cos();
            a += *x as f64 * s;
            b += *x as f64 * c;
        }
        ((a * a + b * b).sqrt() / v.len() as f64) as f32
    }
    fn band(v: &[f32], hz: f32) -> f32 {
        (0..40).map(|i| power(v, hz * (1.0 + i as f32 * 0.004)).powi(2)).sum::<f32>()
    }
    #[test]
    fn nothing_is_too_loud_or_silent() {
        for s in Sound::NOISES.into_iter().chain([Sound::Tone(528)]) {
            let v = take(&s, 20);
            let top = v.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            let mean = v.iter().sum::<f32>() / v.len() as f32;
            let loud = (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            assert!(v.iter().all(|x| x.is_finite()) && top < 1.0, "{s:?} {top}");
            assert!(loud > 0.02 && loud < 0.3, "{s:?} {loud}");
            assert!(mean.abs() < 0.03, "{s:?} {mean}");
        }
    }
    #[test]
    fn tones_have_their_pitch() {
        for hz in TONES {
            let v = take(&Sound::Tone(hz), 1);
            assert!((power(&v, hz as f32) - 0.125).abs() < 0.002, "{hz}");
            assert!(power(&v, hz as f32 * 1.1) < 0.02, "{hz}");
        }
    }
    #[test]
    fn noises_have_their_colour() {
        // How much weaker it is four octaves up: not at all, 12 dB, 24 dB.
        for (s, db) in [(Sound::White, 0.0), (Sound::Pink, 12.0), (Sound::Brown, 24.0)] {
            let v = take(&s, 4);
            let fall = 10.0 * (band(&v, 250.0) / band(&v, 4000.0)).log10();
            assert!((fall - db).abs() < 4.0, "{s:?} {fall}");
        }
    }
    #[test]
    fn the_ears_hear_different_noise() {
        let mut m = Maker::new(&Sound::Pink).unwrap();
        let v: Vec<[f32; 2]> = (0..48000).map(|_| m.sample()).collect();
        let (both, one) = v.iter().fold((0.0, 0.0), |a, x| (a.0 + x[0] * x[1], a.1 + x[0] * x[0]));
        assert!((both / one).abs() < 0.2, "{}", both / one);
    }
    #[test]
    fn keys() {
        for s in Sound::NOISES.into_iter().chain([Sound::Tone(432), Sound::File("Blue whale.mp3".into())]) {
            assert_eq!(Sound::parse(&s.key()), Some(s));
        }
        for bad in ["", "tone:5", "tone:x", "file:..\\x.mp3", "file:C:x.mp3", "file:notes.txt", "loud"] {
            assert_eq!(Sound::parse(bad), None, "{bad}");
        }
    }
}
