//! Behind the randomizer. What comes out is decided at once; the panel only takes its time to show it.
use crate::app::{App, Tick};
use crate::state::*;
use crate::views::topic;
use smooth_core::chance::{self, Way};
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::ink::Point;
use smooth_core::Rect;
use smooth_platform::{clipboard, util};
use std::time::{Duration, Instant};

/// How long each of them takes, in milliseconds.
pub const SPIN: u64 = 5200;
pub const ROLL: u64 = 1900;
pub const TOSS: u64 = 1700;
pub const PULL: u64 = 2300;
pub const MIX: u64 = 650;

impl App {
    pub fn open_random(&mut self) {
        self.st.drafts.insert(Field::Choice, TextBox::default());
        self.st.chance.began = None;
        self.random(Random::Show(self.st.cfg.randomizer.tab));
    }
    /// Show how it comes about, or only what came of it if the user does not care for that.
    fn begin(&mut self, ms: u64) {
        self.st.chance.began = self.st.cfg.randomizer.animate.then(|| (Instant::now(), Duration::from_millis(ms)));
        self.st.chance.seed = util::random();
        self.later(Tick::Chance, 0);
        self.dirty |= topic::CHANCE;
    }
    pub fn chance_tick(&mut self) {
        let open = self.panel() == Some(&What::Widget(Island::Randomizer));
        let c = &mut self.st.chance;
        let Some((at, long)) = c.began else { return };
        let left = long.saturating_sub(at.elapsed());
        if left.is_zero() || !open {
            c.began = None;
        } else if self.st.cfg.randomizer.tab == Way::Wheel {
            // The compositor turns the wheel. Nothing to paint before it stands still.
            return self.later(Tick::Chance, left.as_millis() as u64 + 1);
        } else {
            self.after(Tick::Chance, 8);
        }
        self.dirty |= topic::CHANCE;
    }
    pub fn random(&mut self, what: Random) {
        let mut next = util::random;
        let cfg = self.st.cfg.randomizer.clone();
        self.dirty |= topic::CHANCE;
        match what {
            Random::Show(t) => {
                self.st.chance.began = None;
                self.set(|c| c.randomizer.tab = t);
                self.set_field((t == Way::Wheel).then_some(Field::Choice));
                if t == Way::Password {
                    self.random(Random::New);
                } else {
                    self.st.chance.forget();
                }
            }
            Random::Spin => {
                let (c, n) = (&mut self.st.chance, cfg.options.len());
                if n == 0 || c.began.is_some() {
                    return;
                }
                let winner = chance::below(n, &mut next);
                c.from = c.to.rem_euclid(360.0);
                c.to = chance::landing(n, winner, chance::below(1001, &mut next) as f32 / 1000.0, c.from, 6);
                c.won = Some(winner);
                self.begin(SPIN);
            }
            Random::Add => {
                let typed = self.st.draft(Field::Choice).to_string();
                // Enter in an empty field gets things going.
                if typed.trim().is_empty() {
                    return self.random(Random::Spin);
                }
                self.still();
                self.set(|c| _ = chance::add(&mut c.randomizer.options, &typed));
                self.st.drafts.insert(Field::Choice, TextBox::default());
                self.dirty |= topic::EDIT;
            }
            Random::Remove(i) => {
                self.still();
                self.set(|c| {
                    if i < c.randomizer.options.len() {
                        c.randomizer.options.remove(i);
                    }
                });
            }
            Random::Clear => {
                self.still();
                self.set(|c| c.randomizer.options.clear());
            }
            Random::Dice(by) => {
                self.set(|c| c.randomizer.dice = c.randomizer.dice.saturating_add_signed(by));
                self.no_dice();
            }
            Random::Sides(n) => {
                self.set(|c| c.randomizer.sides = n);
                self.no_dice();
            }
            Random::Roll => {
                self.st.chance.dice = chance::roll(cfg.dice, cfg.sides, &mut next);
                self.begin(ROLL);
            }
            Random::Toss => {
                let c = &mut self.st.chance;
                c.was = c.coin.unwrap_or(true);
                c.coin = Some(chance::below(2, &mut next) == 0);
                self.begin(TOSS);
            }
            Random::Pull => {
                if !self.st.chance.ink.enough() {
                    return;
                }
                let (cards, number, of) = crate::journal::pull(&self.st, cfg.cards as usize, self.st.chance.ink.traits().seed());
                (self.st.chance.cards, self.st.chance.order) = (cards, (number, of));
                self.begin(PULL);
            }
            Random::Cards(n) => {
                self.set(|c| c.randomizer.cards = n);
                // The same drawing says what the others are.
                if !self.st.chance.cards.is_empty() && n != cfg.cards {
                    self.random(Random::Pull);
                }
            }
            Random::Reading(r) => {
                // Another question, and another drawing for it.
                if r != cfg.reading {
                    self.set(|c| c.randomizer.reading = r);
                    self.random(Random::Wipe);
                }
            }
            Random::Wipe => {
                self.st.chance.began = None;
                self.st.chance.wipe();
            }
            Random::New => {
                self.st.chance.password = cfg.password.make(&mut next);
                self.st.chance.copied = false;
                self.begin(MIX);
            }
            Random::Flip(p) => {
                self.set(|c| {
                    let r = &mut c.randomizer.password;
                    let x = match p {
                        Part::Capitals => &mut r.capitals,
                        Part::Digits => &mut r.digits,
                        Part::Symbols => &mut r.symbols,
                        Part::Clear => &mut r.clear,
                    };
                    *x ^= true;
                });
                self.random(Random::New);
            }
            Random::Copy => {
                // It is shown nowhere else, and kept nowhere.
                self.st.chance.copied = self.run.hands_off || clipboard::write_secret(self.link_host(), &self.st.chance.password);
            }
        }
    }
    /// The pen touches the canvas `r`, or has moved on it.
    pub fn draw_ink(&mut self, r: Rect, (x, y): (f32, f32), begins: bool) {
        let c = &mut self.st.chance;
        let at = c.inked.get_or_insert_with(Instant::now).elapsed().as_millis() as u32;
        let p = Point { x: x.clamp(r.x, r.right()) - r.x, y: y.clamp(r.y, r.bottom()) - r.y, at };
        if begins {
            c.ink.begin(p);
        } else if !c.ink.go(p) {
            return;
        }
        self.dirty |= topic::CHANCE;
    }
    /// The slider for the length of the password.
    pub fn password_length(&mut self, v: f32) {
        let (least, most) = chance::LENGTHS;
        let n = least + (v * (most - least) as f32).round() as u8;
        if n != self.st.cfg.randomizer.password.length {
            self.set(|c| c.randomizer.password.length = n);
            self.random(Random::New);
        }
    }
    /// The wheel is about to have other sectors, so nothing on it has won.
    fn still(&mut self) {
        (self.st.chance.began, self.st.chance.won) = (None, None);
    }
    fn no_dice(&mut self) {
        self.st.chance.began = None;
        self.st.chance.dice.clear();
    }
}
