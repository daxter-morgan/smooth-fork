//! The pets: what they cost, what they need, what they eat, how they play, and the Wuwabucks that pay for it. None of them ever dies;
//! at worst one is hungry, bored and lonely, and says so.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Dog,
    Cat,
    Bird,
    Pony,
}
impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Dog, Kind::Cat, Kind::Bird, Kind::Pony];
    pub fn name(self) -> &'static str {
        ["Chewy", "Luca", "Mango", "Miles"][self as usize]
    }
    /// In Wuwabucks, once.
    pub fn price(self) -> u64 {
        [500, 1000, 250, 2500][self as usize]
    }
    /// To bring it back from the stable.
    pub fn fee(self) -> u64 {
        self.price() / 2
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Food,
    Fun,
    Love,
}
impl Need {
    pub const ALL: [Need; 3] = [Need::Food, Need::Fun, Need::Love];
}
/// Hours in which each of them runs out.
const HOURS: [f32; 3] = [8.0, 6.0, 10.0];
/// Below this it complains.
pub const LOW: f32 = 0.3;
/// So much is left at least of everything after the computer was off.
const MORNING: f32 = 0.2;
const CONTENT: f32 = 0.6;
const RICH: u64 = 9_999_999;
/// So many keys pressed anywhere are worth one Wuwabuck, and more than this in a minute is not typing any more.
pub const KEYS: u32 = 6;
const MOST_KEYS: u32 = 720;
/// How long the stable keeps a pet, in seconds.
pub const STAY: i64 = 7 * 86400;
/// What the three dishes of each pet cost, and how much of the hunger they still.
pub const DISHES: [(u64, f32); 3] = [(250, 0.2), (600, 0.45), (1250, 0.9)];
/// For playing at all, and for every round that was won on top of it.
pub const TREAT: u64 = 100;
pub const PRIZE: u64 = 50;
/// A game makes this hungry.
pub const EFFORT: f32 = 0.05;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    /// The one that is seen on the bar, if it has been bought and is not in the stable.
    pub who: Kind,
    pub owned: [bool; 4],
    /// From when on each of them may leave the stable; 0 for those that are not in it.
    stabled: [i64; 4],
    pub coins: u64,
    /// Keys that have not made a whole Wuwabuck yet. Only their number is known, never which ones they were.
    typed: u32,
    /// The minute it is, and how many keys have counted in it.
    #[serde(skip)]
    minute: (i64, u32),
    /// The island is not on the bar: all of them are looked after, and nobody needs anything.
    asleep: bool,
    /// When the needs were looked at last.
    at: i64,
    /// Food, fun and love of each, from 0 to 1. Nobody needs anything in the stable.
    needs: [[f32; 3]; 4],
}
impl Default for Home {
    fn default() -> Self {
        Home { who: Kind::Dog, owned: [false; 4], stabled: [0; 4], coins: 10, typed: 0, minute: (0, 0), asleep: false, at: 0, needs: [[0.7; 3]; 4] }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fed {
    Ate,
    Full,
    Poor,
}
impl Home {
    /// For trying things out: every pet is here already, and there is plenty to spend.
    pub fn open_house(&mut self) {
        (self.owned, self.stabled, self.coins) = ([true; 4], [0; 4], 100_000);
    }
    /// Whether it is out and about: bought, and not in the stable.
    pub fn has(&self, k: Kind) -> bool {
        self.owned[k as usize] && self.stabled[k as usize] == 0
    }
    /// Until when it has to stay in the stable, if it is there.
    pub fn stays(&self, k: Kind) -> Option<i64> {
        Some(self.stabled[k as usize]).filter(|t| self.owned[k as usize] && *t != 0)
    }
    /// All that are out, the one on the bar first.
    pub fn out(&self) -> impl Iterator<Item = Kind> + '_ {
        self.here().into_iter().chain(Kind::ALL.into_iter().filter(|k| *k != self.who && self.has(*k)))
    }
    /// Off to the stable for that many seconds. Another one takes its place on the bar.
    pub fn stable(&mut self, k: Kind, now: i64, stay: i64) -> bool {
        if !self.has(k) {
            return false;
        }
        self.pass(now);
        self.stabled[k as usize] = (now + stay).max(1);
        let next = self.out().next();
        self.who = next.unwrap_or(self.who);
        true
    }
    /// Out again, rested, once its time is over, and for a fee.
    pub fn fetch(&mut self, k: Kind, now: i64) -> bool {
        if self.stays(k).is_none_or(|t| now < t) || self.coins < k.fee() {
            return false;
        }
        self.pass(now);
        self.coins -= k.fee();
        (self.stabled[k as usize], self.who) = (0, k);
        self.needs[k as usize] = self.needs[k as usize].map(|x| x.max(0.7));
        true
    }
    /// The pet that is on the bar. At first there is none.
    pub fn here(&self) -> Option<Kind> {
        Some(self.who).filter(|k| self.has(*k))
    }
    /// It moves in at once. Nothing happens if it is here already, or costs too much.
    pub fn buy(&mut self, k: Kind, now: i64) -> bool {
        if self.owned[k as usize] || self.coins < k.price() {
            return false;
        }
        self.pass(now);
        self.coins -= k.price();
        (self.owned[k as usize], self.who) = (true, k);
        true
    }
    pub fn need(&self, n: Need) -> f32 {
        self.needs[self.who as usize][n as usize]
    }
    fn add(&mut self, n: Need, by: f32) {
        if self.here().is_none() {
            return;
        }
        let x = &mut self.needs[self.who as usize][n as usize];
        *x = (*x + by).clamp(0.0, 1.0);
    }
    /// After loading: time has passed, but nobody could be there to help.
    pub fn wake(&mut self, now: i64) {
        for x in self.needs.iter_mut().flatten() {
            *x = if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.7 };
        }
        // With a clock that was once wrong, a week could last for years.
        for t in &mut self.stabled {
            *t = (*t).min(now + STAY);
        }
        let next = self.out().next();
        self.who = next.unwrap_or(self.who);
        let before = self.needs;
        self.pass(now);
        for (x, was) in self.needs.iter_mut().flatten().zip(before.into_iter().flatten()) {
            *x = x.max(was.min(MORNING));
        }
    }
    /// Time passes for all that are out. Tells what has just become urgent, and for whom.
    pub fn pass(&mut self, now: i64) -> Option<(Kind, Need)> {
        if self.asleep {
            return None;
        }
        // The clock may have been set back, and at first there is no "last time".
        let hours = if self.at > 0 { (now - self.at).max(0) as f32 / 3600.0 } else { 0.0 };
        self.at = now;
        let mut new = None;
        for k in self.out().collect::<Vec<_>>() {
            for n in Need::ALL {
                let x = &mut self.needs[k as usize][n as usize];
                let was = *x;
                *x = (was - hours / HOURS[n as usize]).clamp(0.0, 1.0);
                if was >= LOW && *x < LOW {
                    new = new.or(Some((k, n)));
                }
            }
        }
        new
    }
    /// The island goes: everybody sleeps, without a week in the stable and without a fee. Tells whether that is new.
    pub fn sleep(&mut self, now: i64) -> bool {
        self.pass(now);
        !std::mem::replace(&mut self.asleep, true)
    }
    /// The island is back, and so are they, as they were.
    pub fn rise(&mut self, now: i64) -> bool {
        if self.asleep {
            self.at = now;
        }
        std::mem::take(&mut self.asleep)
    }
    /// So many keys were pressed. Tells what they earned.
    pub fn typed(&mut self, keys: u32, now: i64) -> u64 {
        let m = now.div_euclid(60);
        if self.minute.0 != m {
            self.minute = (m, 0);
        }
        let n = keys.min(MOST_KEYS - self.minute.1);
        self.minute.1 += n;
        self.typed = self.typed % KEYS + n;
        let coins = (self.typed / KEYS) as u64;
        self.typed %= KEYS;
        self.earn(coins);
        coins
    }
    /// Another one of those that are out.
    pub fn choose(&mut self, who: Kind, now: i64) {
        if self.has(who) {
            self.pass(now);
            self.who = who;
        }
    }
    /// What the one on the bar wants most, if it is urgent.
    pub fn wants(&self) -> Option<Need> {
        self.wish(self.here()?)
    }
    /// What this one wants most.
    pub fn wish(&self, k: Kind) -> Option<Need> {
        let v = |n: Need| self.needs[k as usize][n as usize];
        Need::ALL.into_iter().filter(|n| self.has(k) && v(*n) < LOW).min_by(|a, b| v(*a).total_cmp(&v(*b)))
    }
    /// Somebody who wants something. The one on the bar goes first.
    pub fn calls(&self) -> Option<(Kind, Need)> {
        self.out().find_map(|k| Some((k, self.wish(k)?)))
    }
    pub fn content(&self) -> bool {
        self.here().is_some() && Need::ALL.iter().all(|n| self.need(*n) >= CONTENT)
    }
    /// What a click is worth: a pet that has everything helps.
    pub fn wage(&self) -> u64 {
        1 + self.content() as u64
    }
    pub fn earn(&mut self, n: u64) {
        self.coins = self.coins.saturating_add(n).min(RICH);
    }
    pub fn feed(&mut self, dish: usize) -> Fed {
        let Some((price, much)) = DISHES.get(dish).copied() else { return Fed::Full };
        // Nobody is not hungry either.
        if self.here().is_none() || self.need(Need::Food) > 0.97 {
            return Fed::Full;
        }
        if self.coins < price {
            return Fed::Poor;
        }
        self.coins -= price;
        self.add(Need::Food, much);
        Fed::Ate
    }
    /// The hand went this far over it; 1 is from one side to the other.
    pub fn rub(&mut self, far: f32) {
        self.add(Need::Love, far.clamp(0.0, 0.25) * 0.05);
    }
    /// A game is over. Playing is fun even for those who miss everything, but it makes hungry.
    pub fn played(&mut self, g: &Game) -> u64 {
        let n = g.caught();
        self.add(Need::Fun, 0.16 + 0.09 * n as f32);
        self.add(Need::Food, -EFFORT);
        self.earn(TREAT + n * PRIZE);
        TREAT + n * PRIZE
    }
}

pub const ROUNDS: usize = 4;
/// Seconds that one round takes.
pub const ROUND: f32 = 2.0;
/// How far off one may be, as a part of the round. Every round is stricter than the one before.
pub const SLACK: [f32; ROUNDS] = [0.12, 0.095, 0.07, 0.05];
/// Something comes along again and again: a ball, a red dot, two notes or a fence. One has to click just when it is there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Game {
    pub who: Kind,
    /// Whether a round is won or lost, once that is clear.
    pub hits: [Option<bool>; ROUNDS],
    /// How many right clicks there were in each.
    pub got: [usize; ROUNDS],
}
impl Game {
    pub fn new(who: Kind) -> Self {
        Game { who, ..Default::default() }
    }
    /// When in a round something is right in front of the pet. The bird sings two notes, and both count.
    pub fn moments(&self) -> &'static [f32] {
        if self.who == Kind::Bird {
            &[0.42, 0.78]
        } else {
            &[0.72]
        }
    }
    /// The round, and how much of it is over. Nothing once the game is.
    pub fn round(secs: f32) -> Option<(usize, f32)> {
        let r = (secs.max(0.0) / ROUND) as usize;
        (r < ROUNDS).then(|| (r, (secs.max(0.0) / ROUND).fract()))
    }
    /// One wrong click loses the round. Tells whether this one was right, if it counts at all.
    pub fn press(&mut self, secs: f32) -> Option<bool> {
        let (r, u) = Game::round(secs)?;
        // The next round may begin under the finger, and nobody means a click that early.
        if self.hits[r].is_some() || u < 0.12 {
            return None;
        }
        let (all, n) = (self.moments(), self.got[r]);
        let there = |i: usize| (u - all[i]).abs() <= SLACK[r];
        // A double click on the first note does no harm.
        if n > 0 && there(n - 1) {
            return None;
        }
        let hit = there(n);
        self.got[r] += hit as usize;
        if !hit || self.got[r] == all.len() {
            self.hits[r] = Some(hit);
        }
        Some(hit)
    }
    /// Once the round at `secs` is won there is nothing to wait for: when the next one begins.
    pub fn skip(&self, secs: f32) -> Option<f32> {
        let (r, _) = Game::round(secs)?;
        (self.hits[r] == Some(true)).then(|| (r + 1) as f32 * ROUND)
    }
    pub fn caught(&self) -> u64 {
        self.hits.iter().filter(|h| **h == Some(true)).count() as u64
    }
}

/// Once in two thousand games the pony is not nice: 0.05%.
pub fn frightens(k: Kind, roll: u32) -> bool {
    k == Kind::Pony && roll.is_multiple_of(2000)
}
/// How long that lasts, in seconds.
pub const FRIGHT: f32 = 1.7;
/// What is heard then, as a WAV file.
pub fn screech() -> Vec<u8> {
    const RATE: u32 = 22050;
    let n = (RATE as f32 * FRIGHT) as u32;
    let (mut phase, mut noise) = ([0.0f32; 4], 0x02f6_e2b1_u32);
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
        // Up at once, then slowly down, trembling; several voices that do not agree.
        let f = (650.0 + 1700.0 * (t / 0.16).min(1.0) - 520.0 * t) * (1.0 + 0.09 * (t * 37.0 * std::f32::consts::TAU).sin());
        let mut v = 0.0;
        for (p, part) in phase.iter_mut().zip([1.0, 1.07, 1.52, 0.49]) {
            *p = (*p + f * part / RATE as f32).fract();
            v += *p * 2.0 - 1.0;
        }
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        v = v * 0.8 + (noise as f32 / u32::MAX as f32 * 2.0 - 1.0) * 1.1;
        let loud = (t / 0.006).min(1.0) * ((FRIGHT - t) / 0.45).clamp(0.0, 1.0);
        out.extend((((v * 1.6).tanh() * loud * 0.9 * i16::MAX as f32) as i16).to_le_bytes());
    }
    out
}

/// What the pet does by itself, and whether it speaks about it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PetCfg {
    pub talk: bool,
    /// Whether it moves even if animations are off in Windows. One that does not is only a picture.
    pub animate: bool,
    /// Whether keys pressed in any program earn something. Nobody is counted who has not asked for it.
    pub typing: bool,
    /// Whether the pony may frighten people, which it hardly ever does.
    pub fright: bool,
}
impl Default for PetCfg {
    fn default() -> Self {
        PetCfg { talk: true, animate: true, typing: false, fright: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: i64 = 3600;
    /// With all four of them.
    fn full(coins: u64) -> Home {
        Home { owned: [true; 4], coins, ..Default::default() }
    }

    #[test]
    fn hunger_comes_with_time_and_is_told_once() {
        let mut h = full(0);
        assert_eq!(h.pass(1000 * H), None, "nothing is known of the time before");
        assert_eq!(h.need(Need::Food), 0.7);
        assert_eq!(h.pass(1002 * H), None);
        assert!((h.need(Need::Food) - 0.45).abs() < 1e-4);
        assert_eq!(h.pass(1003 * H), Some((Kind::Dog, Need::Fun)));
        assert_eq!((h.pass(1003 * H + 60), h.wants()), (None, Some(Need::Fun)));
        h.pass(2000 * H);
        assert_eq!(Need::ALL.map(|n| h.need(n)), [0.0; 3], "it never gets worse than that");
        h.pass(10 * H);
        h.pass(11 * H);
        assert_eq!(h.need(Need::Food), 0.0, "a clock that was set back does no harm");
    }
    #[test]
    fn a_night_without_the_computer_is_not_held_against_anyone() {
        let mut h = full(0);
        h.pass(100 * H);
        h.wake(160 * H);
        assert_eq!(Need::ALL.map(|n| h.need(n)), [MORNING; 3]);
        // But nothing gets better by switching it off and on.
        h.pass(161 * H);
        let low = h.need(Need::Fun);
        assert!(low < MORNING);
        h.wake(161 * H);
        assert_eq!(h.need(Need::Fun), low);
        h.needs[0][0] = f32::NAN;
        h.wake(161 * H);
        assert_eq!(h.need(Need::Food), 0.7);
    }
    #[test]
    fn all_that_are_out_need_something() {
        let mut h = full(0);
        h.pass(100 * H);
        h.choose(Kind::Cat, 102 * H);
        assert!((h.need(Need::Food) - 0.45).abs() < 1e-4);
        h.needs[Kind::Cat as usize] = [1.0; 3];
        // The one on the bar is fine, but the others call.
        assert_eq!((h.pass(103 * H), h.wants()), (Some((Kind::Dog, Need::Fun)), None));
        assert_eq!(h.calls(), Some((Kind::Dog, Need::Fun)));
        assert_eq!(h.out().collect::<Vec<_>>(), [Kind::Cat, Kind::Dog, Kind::Bird, Kind::Pony]);
    }
    #[test]
    fn the_stable_keeps_a_pet_for_a_week_and_wants_a_fee() {
        let (mut h, start) = (full(300), 1000 * H);
        h.pass(start);
        assert!(h.stable(Kind::Dog, start, STAY) && !h.stable(Kind::Dog, start, STAY));
        assert_eq!((h.here(), h.has(Kind::Dog), h.stays(Kind::Dog)), (Some(Kind::Cat), false, Some(start + STAY)));
        // It can be neither chosen, bought again nor fetched too early.
        h.choose(Kind::Dog, start);
        assert!(!h.buy(Kind::Dog, start) && !h.fetch(Kind::Dog, start + STAY - 1));
        assert_eq!((h.who, h.coins), (Kind::Cat, 300));
        h.pass(start + STAY);
        assert_eq!(h.needs[Kind::Dog as usize], [0.7; 3], "nobody is hungry there");
        assert!(h.fetch(Kind::Dog, start + STAY));
        assert_eq!((h.here(), h.coins, h.stays(Kind::Dog)), (Some(Kind::Dog), 50, None));
        assert!(h.stable(Kind::Dog, start, 0) && !h.fetch(Kind::Dog, start), "too poor");
        // With all of them away nobody is here, and nothing breaks.
        for k in Kind::ALL {
            h.stable(k, start, STAY);
        }
        assert_eq!((h.here(), h.calls(), h.pass(start + 9 * H), h.feed(0)), (None, None, None, Fed::Full));
        // It is kept, and a clock that was years ahead does not make it longer.
        h.stabled[0] = i64::MAX;
        let mut again: Home = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        again.wake(start);
        assert_eq!(again.stays(Kind::Dog), Some(start + STAY));
        assert_eq!(Kind::ALL.map(Kind::fee), [250, 500, 125, 1250]);
    }
    #[test]
    fn nobody_lives_here_before_it_is_bought() {
        let mut h = Home::default();
        h.pass(100 * H);
        assert_eq!((h.pass(500 * H), h.here(), h.wants(), h.content(), h.wage()), (None, None, None, false, 1));
        h.rub(0.2);
        h.choose(Kind::Cat, 500 * H);
        assert_eq!((h.who, h.need(Need::Love), h.feed(0)), (Kind::Dog, 0.7, Fed::Full));
        // Clicks alone have to be enough for the first one.
        assert!(!h.buy(Kind::Bird, 500 * H));
        (0..240).for_each(|_| h.earn(h.wage()));
        assert!(h.buy(Kind::Bird, 500 * H) && !h.buy(Kind::Bird, 500 * H));
        assert_eq!((h.here(), h.coins, h.need(Need::Food)), (Some(Kind::Bird), 0, 0.7));
        h.pass(502 * H);
        assert!(h.need(Need::Food) < 0.5, "from now on it is hungry like any other");
        // What was kept before pets had a price has no owner.
        let old: Home = serde_json::from_str(r#"{"who":"cat","coins":40}"#).unwrap();
        assert_eq!((old.here(), old.coins), (None, 40));
    }
    #[test]
    fn without_the_island_nobody_waits_or_starves() {
        let mut h = full(40);
        h.pass(100 * H);
        assert!(h.sleep(101 * H) && !h.sleep(102 * H));
        let before = h.needs;
        assert_eq!(h.pass(400 * H), None);
        // Not even if the computer was off in between.
        let mut h: Home = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        h.wake(500 * H);
        assert_eq!(h.needs, before);
        assert!(h.rise(501 * H) && !h.rise(501 * H));
        h.pass(501 * H);
        assert_eq!((h.needs, h.coins, h.out().count()), (before, 40, 4));
        h.pass(502 * H);
        assert!(h.need(Need::Food) < before[0][0]);
    }
    #[test]
    fn typing_pays_by_the_number_of_keys() {
        let mut h = full(0);
        assert_eq!((h.typed(5, 600), h.typed(1, 601), h.typed(13, 602)), (0, 1, 2));
        assert_eq!((h.typed(5, 603), h.coins), (1, 4), "nothing is lost in between");
        // Nobody types faster than that, but the next minute is a new one.
        assert_eq!(h.typed(100_000, 604), (720 - 24) / 6);
        assert_eq!((h.typed(60, 659), h.typed(60, 660)), (0, 10));
        assert!(!PetCfg::default().typing, "only for those who ask for it");
    }
    #[test]
    fn a_fright_is_rare_and_only_from_the_pony() {
        assert_eq!((0..200_000).filter(|r| frightens(Kind::Pony, *r)).count(), 100);
        assert!(!frightens(Kind::Cat, 0));
        let w = screech();
        assert_eq!((&w[..4], w.len()), (&b"RIFF"[..], 44 + (22050.0 * FRIGHT) as usize * 2));
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
        let peak = w[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap();
        assert!(peak > 25_000);
    }
    #[test]
    fn food_costs_and_nobody_overeats() {
        let mut h = full(1500);
        assert_eq!(h.feed(2), Fed::Ate);
        assert_eq!((h.coins, h.need(Need::Food)), (250, 1.0));
        assert_eq!((h.feed(0), h.coins), (Fed::Full, 250));
        h.needs[0][0] = 0.1;
        assert_eq!((h.feed(1), h.coins), (Fed::Poor, 250));
        assert_eq!((h.feed(0), h.coins), (Fed::Ate, 0));
        assert_eq!(h.feed(9), Fed::Full);
        // There is always a way to earn more, and more of it for a happy pet.
        assert_eq!(h.wage(), 1);
        h.needs[0] = [1.0; 3];
        assert_eq!(h.wage(), 2);
        h.earn(u64::MAX);
        assert_eq!(h.coins, RICH);
    }
    #[test]
    fn a_game_is_about_the_right_moment() {
        let mut g = Game::new(Kind::Dog);
        let m = g.moments()[0];
        assert_eq!(g.press(0.1), None, "too early to mean anything");
        assert_eq!((g.press(0.4), g.skip(0.4)), (Some(false), None));
        assert_eq!(g.press(ROUND * m), None, "one click for each round");
        assert_eq!(g.press(ROUND * (1.0 + m)), Some(true));
        assert_eq!(g.skip(ROUND * (1.0 + m)), Some(ROUND * 2.0), "whoever is right need not wait");
        // What was good enough at first is too late in the end.
        let late = m + SLACK[0] * 0.9;
        assert_eq!(Game::new(Kind::Dog).press(ROUND * late), Some(true));
        assert_eq!(g.press(ROUND * (3.0 + late)), Some(false));
        assert!(SLACK.windows(2).all(|s| s[1] < s[0]));
        assert_eq!(g.press(ROUND * ROUNDS as f32 + 0.1), None);
        let mut h = full(0);
        assert_eq!((h.played(&g), h.coins), (150, 150));
        assert!((h.need(Need::Food) - 0.65).abs() < 1e-4, "playing makes hungry");
        assert!((h.need(Need::Fun) - 0.95).abs() < 1e-4);
        h.rub(f32::INFINITY);
        assert!(h.need(Need::Love) < 0.72, "one stroke is not enough");
    }
    #[test]
    fn the_bird_needs_both_notes() {
        let mut g = Game::new(Kind::Bird);
        let at = |r: usize, n: usize| ROUND * (r as f32 + Game::new(Kind::Bird).moments()[n]);
        assert_eq!((g.press(at(0, 0)), g.hits[0], g.skip(at(0, 0))), (Some(true), None, None), "one is not enough");
        assert_eq!(g.press(at(0, 0) + 0.05), None);
        assert_eq!((g.press(at(0, 1)), g.hits[0]), (Some(true), Some(true)));
        assert_eq!((g.press(at(1, 1)), g.hits[1]), (Some(false), Some(false)), "without the first");
        g.press(at(2, 0));
        assert_eq!((g.press(at(2, 0) + 0.4), g.hits[2]), (Some(false), Some(false)), "in between");
        g.press(at(3, 0));
        assert_eq!((g.hits[3], g.caught()), (None, 1));
        // The two are never there at the same time.
        assert!(g.moments()[1] - g.moments()[0] > 2.0 * SLACK[0]);
    }
}
