//! How long somebody has been sitting, watching and looking at the screen, and when to say something about it.
//! Nothing here can see the user: whether they sit is asked, and being away counts as having got up.
use crate::date::Date;
use crate::quickadd::duration;
use serde::{Deserialize, Serialize};

/// Away or without a video for this long is a break.
pub const REST: i64 = 5 * 60;
/// Whoever goes on sitting is asked again after this.
pub const AGAIN: i64 = 15 * 60;
/// Longer between two looks, and the computer was asleep or this program was not running.
const GAP: i64 = 150;
const MOST: usize = 30;
const STEPS: [i64; 13] = [5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240, 360, 480];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Sit,
    Water,
    Video,
    Screen,
    /// One of the user's own.
    Own(String),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub kind: Kind,
    /// Seconds.
    pub every: i64,
    pub on: bool,
    /// Seconds since the last time.
    #[serde(default)]
    pub gone: i64,
    /// What `gone` was when it was last mentioned.
    #[serde(default)]
    pub told: i64,
    /// Mentioned, and not answered yet.
    #[serde(default)]
    pub open: bool,
}
impl Check {
    fn new(kind: Kind, minutes: i64, on: bool) -> Check {
        Check { kind, every: minutes * 60, on, gone: 0, told: 0, open: false }
    }
    fn restart(&mut self) {
        (self.gone, self.told, self.open) = (0, 0, false);
    }
    fn due(&self) -> bool {
        self.on && self.gone - self.told >= self.every
    }
    /// It wants an answer.
    pub fn waits(&self) -> bool {
        self.on && (self.open || self.due())
    }
    /// How much of the time is over, 0–1.
    pub fn share(&self) -> f32 {
        if self.waits() {
            return 1.0;
        }
        ((self.gone - self.told).max(0) as f32 / self.every.max(1) as f32).min(1.0)
    }
}

/// What can be seen from here.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub utc: i64,
    pub today: Date,
    /// Keys or the pointer were used a moment ago.
    pub here: bool,
    pub video: bool,
    /// Seconds in front of the screen today.
    pub screen: i64,
    /// Not a moment to say anything.
    pub quiet: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wellness {
    pub checks: Vec<Check>,
    pub standing: bool,
    pub day: Date,
    pub glasses: u32,
    /// Seconds of video today.
    pub watched: i64,
    seen: i64,
    away: i64,
    still: i64,
}
impl Default for Wellness {
    fn default() -> Self {
        let checks = vec![Check::new(Kind::Sit, 45, true), Check::new(Kind::Water, 60, true), Check::new(Kind::Video, 60, true), Check::new(Kind::Screen, 120, true)];
        Wellness { checks, standing: false, day: Date::default(), glasses: 0, watched: 0, seen: 0, away: 0, still: 0 }
    }
}
impl Wellness {
    /// Make good what a file may lack.
    pub fn repair(&mut self) {
        // Their order is the user's. Those of this program are there once each.
        let usual = Wellness::default().checks;
        let (mut seen, mut own) = (vec![], 0);
        self.checks.retain(|c| {
            if let Kind::Own(_) = c.kind {
                own += 1;
                return own + usual.len() <= MOST;
            }
            let first = !seen.contains(&c.kind);
            seen.push(c.kind.clone());
            first
        });
        for c in usual.into_iter().filter(|c| !seen.contains(&c.kind)) {
            let at = self.checks.iter().rposition(|c| !matches!(c.kind, Kind::Own(_))).map_or(0, |i| i + 1);
            self.checks.insert(at, c);
        }
        for c in &mut self.checks {
            c.every = c.every.clamp(60, 86_400);
            c.gone = c.gone.max(0);
            c.told = c.told.min(c.gone);
        }
    }
    /// Swap a check with the one before or after it.
    pub fn shift(&mut self, i: usize, earlier: bool) {
        let to = if earlier { i.wrapping_sub(1) } else { i + 1 };
        if i.max(to) < self.checks.len() {
            self.checks.swap(i, to);
        }
    }
    /// Look at the clock. Gives back what has to be said now.
    pub fn pass(&mut self, n: Now) -> Vec<Kind> {
        let secs = if self.seen == 0 { 0 } else { (n.utc - self.seen).max(0) };
        self.seen = n.utc;
        let new_day = self.day != n.today;
        if new_day {
            (self.day, self.glasses, self.watched) = (n.today, 0, 0);
        }
        // Whoever watches does not touch anything.
        let live = secs <= GAP;
        let here = n.here || n.video;
        self.away = if live && here { 0 } else { self.away + secs };
        if live && n.video {
            self.still = 0;
            self.watched += secs;
        } else {
            self.still += secs;
        }
        if self.away >= REST {
            self.standing = false;
        }
        let mut say = vec![];
        for c in &mut self.checks {
            match c.kind {
                Kind::Sit if self.away >= REST => c.restart(),
                Kind::Sit if live && here => c.gone += secs,
                Kind::Video if self.still >= REST => c.restart(),
                Kind::Video if live && n.video => c.gone += secs,
                Kind::Screen => {
                    if new_day {
                        c.restart();
                    }
                    c.gone = n.screen;
                    c.told = c.told.min(c.gone);
                }
                Kind::Water | Kind::Own(_) if c.on => c.gone += secs,
                _ => {}
            }
            if c.due() && here && !n.quiet {
                (c.told, c.open) = (c.gone, true);
                say.push(c.kind.clone());
            }
        }
        say
    }
    pub fn get(&self, k: &Kind) -> Option<&Check> {
        self.checks.iter().find(|c| c.kind == *k)
    }
    /// The first that wants an answer.
    pub fn waiting(&self) -> Option<&Check> {
        self.checks.iter().find(|c| c.waits())
    }
    pub fn done(&mut self, i: usize) {
        let Some(c) = self.checks.get_mut(i) else { return };
        match c.kind {
            Kind::Water => {
                self.glasses += 1;
                c.restart();
            }
            Kind::Own(_) => c.restart(),
            // These go on whatever is said.
            _ => (c.told, c.open) = (c.gone, false),
        }
    }
    /// The answer to whether they sit, or a change of their own accord.
    pub fn stand(&mut self, up: bool) {
        let changed = self.standing != up;
        self.standing = up;
        let Some(c) = self.checks.iter_mut().find(|c| c.kind == Kind::Sit) else { return };
        if changed {
            c.restart();
        } else if c.waits() {
            (c.told, c.open) = (c.gone - c.every + AGAIN.min(c.every), false);
        }
    }
    pub fn flip(&mut self, i: usize) {
        if let Some(c) = self.checks.get_mut(i) {
            c.on ^= true;
            match c.kind {
                Kind::Water | Kind::Own(_) => c.restart(),
                _ => (c.told, c.open) = (c.gone, false),
            }
        }
    }
    pub fn step(&mut self, i: usize, up: bool) {
        if let Some(c) = self.checks.get_mut(i) {
            let all = STEPS.map(|m| m * 60);
            c.every = if up { all.iter().find(|s| **s > c.every) } else { all.iter().rev().find(|s| **s < c.every) }.copied().unwrap_or(c.every);
        }
    }
    pub fn delete(&mut self, i: usize) {
        if matches!(self.checks.get(i), Some(Check { kind: Kind::Own(_), .. })) {
            self.checks.remove(i);
        }
    }
    /// `Stretch 45m`, `Eye drops every 2 hours`. `false` if there is nothing to be reminded of.
    pub fn add(&mut self, text: &str) -> bool {
        let Some((name, every)) = parse(text) else { return false };
        if self.checks.len() >= MOST {
            return false;
        }
        self.checks.push(Check { every, ..Check::new(Kind::Own(name), 60, true) });
        true
    }
}

fn parse(text: &str) -> Option<(String, i64)> {
    let mut w: Vec<&str> = text.split_whitespace().collect();
    let joins = |s: &str| ["every", "each", "co"].contains(&s.to_lowercase().as_str());
    let mut every = 3600;
    if w.len() > 2 && joins(w[w.len() - 2]) && ["hour", "godzinę", "godzine"].contains(&w[w.len() - 1].to_lowercase().as_str()) {
        w.truncate(w.len() - 2);
    } else {
        for n in (1..=4).rev().filter(|n| *n < w.len()).collect::<Vec<_>>() {
            let (head, tail) = w.split_at(w.len() - n);
            let tail = tail.join(" ");
            // A number alone may belong to the name: "Vitamin B 12".
            let clear = tail.starts_with(|c: char| c.is_ascii_digit()) && (tail.contains(char::is_alphabetic) || head.last().is_some_and(|h| joins(h)));
            if let Some(d) = duration(&tail).filter(|_| clear) {
                every = d;
                w.truncate(w.len() - n);
                break;
            }
        }
        if w.len() > 1 && joins(w[w.len() - 1]) {
            w.pop();
        }
    }
    let name = w.join(" ");
    (!name.is_empty()).then_some((name, every.clamp(60, 86_400)))
}

#[cfg(test)]
mod tests {
    use super::*;
    const START: i64 = 1_000_000;
    fn now(min: i64) -> Now {
        Now { utc: START + min * 60, today: Date::new(2026, 12, 24), here: true, video: false, screen: 0, quiet: false }
    }
    /// A day with only this check, looked at every minute.
    fn only(k: Kind) -> Wellness {
        let mut w = Wellness::default();
        w.checks.iter_mut().for_each(|c| c.on = c.kind == k);
        w.pass(now(0));
        w
    }
    #[test]
    fn it_asks_whether_somebody_still_sits() {
        let mut w = only(Kind::Sit);
        let said: Vec<i64> = (1..=60).filter(|m| !w.pass(now(*m)).is_empty()).collect();
        assert_eq!(said, [45]);
        assert!(w.waiting().is_some());
        w.stand(false);
        assert!(w.waiting().is_none());
        let said: Vec<i64> = (61..=80).filter(|m| !w.pass(now(*m)).is_empty()).collect();
        assert_eq!(said, [75], "still sitting: again after 15 minutes");
        w.stand(true);
        assert_eq!((w.standing, w.checks[0].gone), (true, 0));
    }
    #[test]
    fn going_away_is_getting_up() {
        let mut w = only(Kind::Sit);
        (1..=30).for_each(|m| drop(w.pass(now(m))));
        (31..=33).for_each(|m| drop(w.pass(Now { here: false, ..now(m) })));
        w.pass(now(34));
        assert_eq!(w.checks[0].gone, 31 * 60, "a moment is not a break");
        (35..=40).for_each(|m| drop(w.pass(Now { here: false, ..now(m) })));
        assert_eq!(w.checks[0].gone, 0);
        (41..=60).for_each(|m| drop(w.pass(Now { here: false, video: true, ..now(m) })));
        assert_eq!(w.checks[0].gone, 20 * 60, "watching is sitting, too");
        w.pass(now(200));
        assert_eq!(w.checks[0].gone, 0, "the computer was asleep");
    }
    #[test]
    fn water_waits_for_somebody_to_be_there() {
        let mut w = only(Kind::Water);
        assert!(w.pass(Now { here: false, ..now(600) }).is_empty());
        assert!(w.pass(Now { quiet: true, ..now(601) }).is_empty() && w.waiting().is_some());
        assert_eq!(w.pass(now(602)), [Kind::Water]);
        assert!(w.pass(now(603)).is_empty(), "once");
        w.done(1);
        assert_eq!((w.glasses, w.waiting()), (1, None));
        w.pass(Now { today: Date::new(2026, 12, 25), ..now(604) });
        assert_eq!(w.glasses, 0);
    }
    #[test]
    fn a_video_is_over_after_a_while() {
        let mut w = only(Kind::Video);
        let said = (1..=61).filter(|m| !w.pass(Now { video: true, ..now(*m) }).is_empty()).count();
        assert_eq!((said, w.watched, w.checks[2].gone), (1, 61 * 60, 61 * 60));
        (62..=64).for_each(|m| drop(w.pass(now(m))));
        assert_eq!(w.checks[2].gone, 61 * 60, "a short pause belongs to it");
        (65..=67).for_each(|m| drop(w.pass(now(m))));
        assert_eq!((w.checks[2].gone, w.watched, w.waiting()), (0, 61 * 60, None));
    }
    #[test]
    fn screen_time_is_mentioned_every_so_often() {
        let mut w = only(Kind::Screen);
        let said: Vec<i64> = (1..=300).filter(|m| !w.pass(Now { screen: m * 60, ..now(*m) }).is_empty()).collect();
        assert_eq!(said, [120, 240]);
        w.pass(Now { today: Date::new(2026, 12, 25), screen: 0, ..now(301) });
        assert!(w.waiting().is_none());
    }
    #[test]
    fn own_checks() {
        for (t, name, min) in [
            ("Stretch 45m", "Stretch", 45),
            ("Eye drops every 2 hours", "Eye drops", 120),
            ("Rozciąganie co 1h 30m", "Rozciąganie", 90),
            ("Vitamin B 12", "Vitamin B 12", 60),
            ("Walk every 20", "Walk", 20),
            ("Blink every hour", "Blink", 60),
        ] {
            assert_eq!(parse(t), Some((name.into(), min * 60)), "{t}");
        }
        assert_eq!(parse("  "), None);
        let mut w = Wellness::default();
        assert!(w.add("Stretch 5m") && !w.add(""));
        w.step(4, true);
        assert_eq!(w.checks[4].every, 600);
        w.delete(0);
        assert_eq!(w.checks.len(), 5, "the built-in ones stay");
        w.delete(4);
        assert_eq!(w.checks.len(), 4);
    }
    #[test]
    fn a_damaged_file_is_made_good() {
        let mut w: Wellness = serde_json::from_str(r#"{"checks":[{"kind":{"own":"Walk"},"every":0,"on":true,"told":9},{"kind":"water","every":600,"on":false}]}"#).unwrap();
        w.repair();
        assert_eq!(w.checks.iter().map(|c| c.kind.clone()).collect::<Vec<_>>(), [Kind::Own("Walk".into()), Kind::Water, Kind::Sit, Kind::Video, Kind::Screen]);
        assert_eq!((w.checks[1].every, w.checks[1].on, w.checks[0].every, w.checks[0].told), (600, false, 60, 0));
        let again: Wellness = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
        assert_eq!(again, w);
    }
    #[test]
    fn the_order_is_the_users() {
        let mut w = Wellness::default();
        w.shift(0, true);
        w.shift(3, false);
        assert_eq!(w, Wellness::default(), "there is nothing on that side");
        w.shift(3, true);
        w.shift(1, true);
        let kinds = |w: &Wellness| w.checks.iter().map(|c| c.kind.clone()).collect::<Vec<_>>();
        let now = kinds(&w);
        assert_eq!(now, [Kind::Water, Kind::Sit, Kind::Screen, Kind::Video]);
        w.repair();
        assert_eq!(kinds(&w), now);
        w.checks.remove(1);
        w.checks.push(w.checks[0].clone());
        w.repair();
        assert_eq!(kinds(&w).len(), 4);
        assert!(w.get(&Kind::Sit).is_some());
    }
}
