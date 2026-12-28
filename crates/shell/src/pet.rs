//! Behind the island with the pet: it gets hungry, is fed, rubbed and played with, earns Wuwabucks, and talks.
use crate::app::{App, Tick};
use crate::overlay::{Panel, Side};
use crate::state::*;
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::pet::{frightens, screech, Fed, Game, Kind, Need, FRIGHT, ROUND, ROUNDS, STAY};
use smooth_platform::{keys, util, voice};
use std::time::{Duration, Instant};

/// Milliseconds between two pictures: in the panel, and on the bar.
const FRAME: u64 = 33;
const SMALL: u64 = 60;
/// How long it moves on the bar before it rests again, in seconds.
pub const LIVELY: f32 = 1.8;
pub const EATING: f32 = 2.4;
/// How long something that flies up is seen.
pub const POP: f32 = 1.1;
/// A bubble stays for so long.
const SAID: Duration = Duration::from_millis(5500);
/// It does not complain more often than this, in seconds.
const AGAIN: u64 = 600;
/// When everything is tried out: how often it speaks, and how long the stable keeps a pet, in seconds.
const RECITE: Duration = Duration::from_secs(5);
const SHORT_STAY: i64 = 30;

/// Why it says something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Noise,
    Want(Need),
    Content,
    Hello,
    Yum,
    Rubbed,
    Full,
    Poor,
    Caught,
    Missed,
    /// After it has frightened somebody.
    Boo,
}
const WHYS: [Why; 12] =
    [Why::Hello, Why::Noise, Why::Content, Why::Want(Need::Food), Why::Want(Need::Fun), Why::Want(Need::Love), Why::Rubbed, Why::Yum, Why::Full, Why::Poor, Why::Caught, Why::Missed];
/// What it could say then.
pub fn lines(who: Kind, why: Why) -> Vec<&'static str> {
    use Kind::*;
    match (why, who) {
        (Why::Noise, Dog) => vec![tr("Woof!"), tr("Arf arf!"), tr("*sniff sniff*")],
        (Why::Noise, Cat) => vec![tr("Meow."), tr("Mrrp?"), tr("*stretches*")],
        (Why::Noise, Bird) => vec![tr("Tweet tweet!"), tr("Chirp!"), tr("*whistles a tune*")],
        (Why::Noise, Pony) => vec![tr("Neigh!"), tr("Pfffrt."), tr("*clip clop*")],
        (Why::Want(Need::Food), Dog) => vec![tr("My bowl is empty!"), tr("I smell nothing. That is the problem.")],
        (Why::Want(Need::Food), Cat) => vec![tr("The service is slow today."), tr("I can see the bottom of my bowl.")],
        (Why::Want(Need::Food), Bird) => vec![tr("Seeds? Seeds!"), tr("My tummy is chirping!")],
        (Why::Want(Need::Food), Pony) => vec![tr("Got any gummies?"), tr("I have the munchies.")],
        (Why::Want(Need::Fun), Dog) => vec![tr("Ball? Ball? BALL?")],
        (Why::Want(Need::Fun), Cat) => vec![tr("Where is the red dot?")],
        (Why::Want(Need::Fun), Bird) => vec![tr("Sing with me!")],
        (Why::Want(Need::Fun), Pony) => vec![tr("My hooves want to jump!")],
        (Why::Want(Need::Love), Dog) => vec![tr("Belly rub, please!")],
        (Why::Want(Need::Love), Cat) => vec![tr("You may pet me now.")],
        (Why::Want(Need::Love), Bird) => vec![tr("Scratch my head?")],
        (Why::Want(Need::Love), Pony) => vec![tr("Would you brush my mane?")],
        (Why::Content, Dog) => vec![tr("You are my favourite human!"), tr("Best day ever!")],
        (Why::Content, Cat) => vec![tr("Purrrr."), tr("You will do.")],
        (Why::Content, Bird) => vec![tr("What a lovely view!"), tr("La la laaa!")],
        (Why::Content, Pony) => vec![tr("Life is a meadow."), tr("I like it here.")],
        (Why::Hello, Dog) => vec![tr("You are back! You are back!")],
        (Why::Hello, Cat) => vec![tr("Oh. It is you.")],
        (Why::Hello, Bird) => vec![tr("Hello hello hello!")],
        (Why::Hello, Pony) => vec![tr("Howdy!")],
        (Why::Yum, Pony) => vec![tr("Duuude."), tr("I can hear colours."), tr("Just one more post.")],
        (Why::Yum, _) => vec![tr("Yum!"), tr("Delicious!"), tr("More of that!")],
        (Why::Rubbed, Dog) => vec![tr("A bit to the left!")],
        (Why::Rubbed, Cat) => vec![tr("Purrrr.")],
        (Why::Rubbed, Bird) => vec![tr("Coo!")],
        (Why::Rubbed, Pony) => vec![tr("Mmmh, right there.")],
        (Why::Full, _) => vec![tr("I am full!")],
        (Why::Poor, _) => vec![tr("We need more Wuwabucks!")],
        (Why::Caught, Dog) => vec![tr("Got it!")],
        (Why::Caught, Cat) => vec![tr("Pounce!")],
        (Why::Caught, Bird) => vec![tr("♪ La!")],
        (Why::Caught, Pony) => vec![tr("Hop!")],
        (Why::Missed, _) => vec![tr("Oops!")],
        (Why::Boo, _) => vec![tr("Hee hee. Got you!")],
    }
}

/// Started with SMOOTH_PETS=1, every pet can be tried without buying it, and nothing of that is kept.
pub fn open_house() -> bool {
    std::env::var_os("SMOOTH_PETS").is_some_and(|v| v == "1")
}

impl App {
    fn pet_here(&self) -> bool {
        self.st.cfg.bar.order.contains(&Island::Pet)
    }
    fn pet_open(&self) -> bool {
        self.panel() == Some(&What::Widget(Island::Pet))
    }
    fn changed(&mut self) {
        self.unsaved.pet = true;
        self.after(Tick::Save, 5000);
        self.dirty |= topic::PET;
    }
    /// At the start, and whenever the settings have changed.
    pub fn look_after_pet(&mut self) {
        let now = util::now();
        if !self.pet_here() {
            self.cancel(Tick::Pet);
            if self.st.pet.home.sleep(now) {
                let p = &mut self.st.pet;
                (p.view, p.game, p.says, p.sure) = (None, None, None, false);
                self.lift_hand();
                self.hush();
                self.changed();
            }
            return;
        }
        if self.st.pet.home.rise(now) {
            self.changed();
        }
        if !self.waiting(Tick::Pet) {
            self.after(Tick::Pet, 0);
        }
    }
    pub fn open_pet(&mut self) {
        self.shown.speech = None;
        self.st.pet.home.pass(util::now());
        // It says hello, unless there is something more important.
        (self.st.pet.view, self.st.pet.sure) = (None, false);
        if self.st.pet.home.here().is_some() {
            let why = self.st.pet.home.wants().map_or(Why::Hello, Why::Want);
            self.speak(why);
        }
        self.later(Tick::Pet, 0);
        self.dirty |= topic::PET;
    }
    /// What was typed since the last time, in any program.
    fn pay_typing(&mut self) {
        if !self.st.cfg.pet.typing {
            return;
        }
        let n = keys::pressed();
        if n > 0 && self.st.pet.home.typed(n, util::now()) > 0 {
            self.unsaved.pet = true;
            self.after(Tick::Save, 60_000);
            self.dirty |= topic::PET;
        }
    }
    /// The pony may have a surprise. The game waits meanwhile.
    fn frighten(&mut self, open: bool) {
        let now = Instant::now();
        let long = Duration::from_secs_f32(FRIGHT);
        let Some(g) = &mut self.st.pet.game else { return };
        match g.scare {
            Some((_, true)) if !open => {
                voice::play(None);
            }
            Some((at, false)) if open && now >= at => {
                static SCREECH: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
                g.scare = Some((now, true));
                g.began += long;
                self.st.pet.says = None;
                voice::play_now(SCREECH.get_or_init(screech));
            }
            Some((at, true)) if at.elapsed() >= long => {
                g.scare = None;
                self.speak(Why::Boo);
            }
            _ => {}
        }
    }
    /// The next picture, as long as somebody can see it move.
    pub fn pet_tick(&mut self) {
        let open = self.pet_open();
        self.pay_typing();
        self.frighten(open);
        let seen = self.visible && !self.game && self.screens.iter().any(|s| s.side == Side::Here && s.island(Island::Pet).is_some());
        if !open {
            self.lift_hand();
        }
        if open_house() && (open || seen && self.shown.panel.is_none()) {
            self.recite();
        }
        // A shadow keeps still.
        let animate = self.st.cfg.pet.animate && self.st.pet.home.has(self.st.pet.shown());
        let p = &mut self.st.pet;
        p.pops.retain(|x| x.0.elapsed().as_secs_f32() < POP);
        if p.says.as_ref().is_some_and(|s| s.1 <= Instant::now()) {
            p.says = None;
            self.dirty |= topic::PET;
        }
        if let Some(g) = p.game.as_ref().filter(|g| !open || g.began.elapsed().as_secs_f32() >= ROUND * ROUNDS as f32) {
            let game = g.game;
            p.game = None;
            // Whoever walks out of a game wins nothing.
            if open {
                let prize = p.home.played(&game);
                p.doing = (Doing::Joy, Instant::now());
                if prize > 0 {
                    p.pops.push((Instant::now(), Pop::Coins(prize)));
                }
                self.changed();
            }
        }
        let p = &mut self.st.pet;
        let next = if open {
            self.dirty |= topic::PET;
            // Even one that keeps still eats, plays and speaks.
            let busy = p.game.is_some() || !p.pops.is_empty() || p.says.is_some() || p.doing.1.elapsed().as_secs_f32() < EATING;
            if animate || busy {
                FRAME
            } else {
                1000
            }
        } else if !seen || !animate {
            p.lively = None;
            5000
        } else if p.lively.is_some_and(|t| t.elapsed().as_secs_f32() < LIVELY) {
            self.dirty |= topic::PET;
            SMALL
        } else if p.lively.take().is_some() {
            // Back to rest, for a while.
            self.dirty |= topic::PET;
            4000 + (util::random() % 7000) as u64
        } else {
            p.lively = Some(Instant::now());
            self.dirty |= topic::PET;
            SMALL
        };
        // In time for the next line, when all of them are tried. If it could not speak, a second is soon enough.
        let next = match RECITE.saturating_sub(self.st.pet.spoke.elapsed()).as_millis() as u64 {
            _ if !open_house() => next,
            0 => next.min(1000),
            ms => next.min(ms + 5),
        };
        self.later(Tick::Pet, next);
    }
    /// Everything it can say, one line after the other.
    fn recite(&mut self) {
        let p = &mut self.st.pet;
        if !self.st.cfg.pet.talk || p.game.is_some() || p.spoke.elapsed() < RECITE || !p.home.has(p.shown()) {
            return;
        }
        let who = p.home.who;
        let mut all: Vec<_> = WHYS.into_iter().flat_map(|w| lines(who, w)).collect();
        all.dedup();
        let said = all[p.line % all.len()];
        p.line += 1;
        self.utter(who, said, false);
    }
    /// Once a minute: needs grow, and it may have something to say.
    pub fn pet_minute(&mut self) {
        self.pay_typing();
        if !self.pet_here() || self.st.pet.home.here().is_none() {
            return;
        }
        let was = self.st.pet.home.calls();
        let new = self.st.pet.home.pass(util::now());
        self.unsaved.pet = true;
        self.after(Tick::Save, 60_000);
        if was != self.st.pet.home.calls() || self.pet_open() {
            self.dirty |= topic::PET;
        }
        let away = util::idle_seconds() >= 180 && !self.run.hands_off;
        if !self.st.cfg.pet.talk || self.shown.panel.is_some() || self.not_now() || away || open_house() {
            return;
        }
        let p = &self.st.pet;
        let quiet = p.spoke.elapsed().as_secs();
        let (me, want) = (p.home.who, p.home.calls());
        let (who, why) = match (new, want) {
            // The first words after the start.
            (_, w) if !p.greeted => w.map_or((me, Why::Hello), |(k, n)| (k, Why::Want(n))),
            (Some((k, n)), _) if quiet >= 60 => (k, Why::Want(n)),
            (_, Some((k, n))) if quiet >= AGAIN => (k, Why::Want(n)),
            (_, None) if quiet >= p.patience => {
                if p.home.content() && util::random().is_multiple_of(2) {
                    (me, Why::Content)
                } else {
                    (me, Why::Noise)
                }
            }
            _ => return,
        };
        self.speak_for(who, why);
    }
    fn speak(&mut self, why: Why) {
        self.speak_for(self.st.pet.home.who, why);
    }
    fn speak_for(&mut self, who: Kind, why: Why) {
        let all = lines(who, why);
        self.utter(who, all[util::random() as usize % all.len()], matches!(why, Why::Want(_)));
    }
    /// In the panel if it is open, or else in a bubble above the island.
    fn utter(&mut self, who: Kind, said: &str, urgent: bool) {
        let p = &mut self.st.pet;
        // Only one of them is seen on the bar; the others have to say who they are.
        let said = if who == p.home.who { said.to_string() } else { format!("{}: {said}", who.name()) };
        // Between four and ten minutes until it chatters again.
        (p.spoke, p.patience, p.greeted) = (Instant::now(), 240 + (util::random() % 360) as u64, true);
        p.says = Some((said.clone(), Instant::now() + SAID));
        if !self.pet_open() {
            let here = self.here();
            let see = |s: &&crate::overlay::Overlay| s.side == Side::Here;
            let of = |s: &crate::overlay::Overlay| Some((s.m.id, s.island(Island::Pet)?));
            let at = self.screens.iter().filter(see).filter(|s| s.m.id == here).chain(self.screens.iter().filter(see)).find_map(of);
            let Some((monitor, from)) = at else { return };
            self.st.pet.lively = Some(Instant::now());
            self.shown.speech = Some(Panel { what: What::Tip(said.clone()), monitor, from });
            self.later(Tick::Hush, SAID.as_millis() as u64);
            if urgent {
                let said = if who == self.st.pet.home.who { format!("{}: {said}", who.name()) } else { said };
                crate::uia::announce(self, &said);
            }
        }
        self.later(Tick::Pet, 0);
        self.dirty |= topic::PET;
    }
    pub fn hush(&mut self) {
        if self.shown.speech.take().is_some() {
            self.dirty |= topic::PET;
        }
    }

    pub fn pet(&mut self, what: PetDo) {
        let now = Instant::now();
        let playing = self.st.pet.game.is_some();
        let sure = std::mem::take(&mut self.st.pet.sure);
        // With a shadow there is nothing to do but to buy it.
        if matches!(what, PetDo::Feed(_) | PetDo::Play | PetDo::Press) && !self.st.pet.home.has(self.st.pet.shown()) {
            return;
        }
        match what {
            PetDo::Choose(k) if !self.st.pet.home.has(k) => {
                let p = &mut self.st.pet;
                (p.view, p.game, p.says) = (Some(k), None, None);
                p.pops.clear();
            }
            PetDo::Stable(k) if !sure => self.st.pet.sure = self.st.pet.home.has(k),
            PetDo::Stable(k) => {
                if !self.st.pet.home.stable(k, util::now(), if open_house() { SHORT_STAY } else { STAY }) {
                    return;
                }
                let p = &mut self.st.pet;
                (p.view, p.game, p.says, p.doing) = (Some(k), None, None, (Doing::Idle, now));
                p.pops.clear();
                self.lift_hand();
            }
            PetDo::Buy(k) | PetDo::Fetch(k) => {
                let home = &mut self.st.pet.home;
                if !(if matches!(what, PetDo::Buy(_)) { home.buy(k, util::now()) } else { home.fetch(k, util::now()) }) {
                    return;
                }
                let p = &mut self.st.pet;
                (p.view, p.doing) = (None, (Doing::Joy, now));
                p.pops = [0.2, 0.5, 0.8].map(|x| (now, Pop::Heart(x))).to_vec();
                self.speak(Why::Hello);
            }
            PetDo::Choose(k) => {
                if k != self.st.pet.shown() {
                    let p = &mut self.st.pet;
                    p.view = None;
                    p.home.choose(k, util::now());
                    (p.game, p.doing, p.line) = (None, (Doing::Joy, now), 0);
                    p.pops.clear();
                    let why = self.st.pet.home.wants().map_or(Why::Hello, Why::Want);
                    self.speak(why);
                }
            }
            PetDo::Earn => {
                let p = &mut self.st.pet;
                let n = p.home.wage();
                p.home.earn(n);
                // Whoever clicks fast sees the last ones.
                if p.pops.len() >= 12 {
                    p.pops.remove(0);
                }
                p.pops.push((now, Pop::Coins(n)));
            }
            PetDo::Feed(_) if playing => return,
            PetDo::Feed(i) => {
                let fed = self.st.pet.home.feed(i);
                self.st.pet.doing = (if fed == Fed::Ate { Doing::Eat(i) } else { Doing::Shake }, now);
                self.speak(match fed {
                    Fed::Ate => Why::Yum,
                    Fed::Full => Why::Full,
                    Fed::Poor => Why::Poor,
                });
            }
            PetDo::Play => {
                let p = &mut self.st.pet;
                p.says = None;
                let who = p.home.who;
                // When everything is tried out, the first game with the pony is the one.
                let sure = open_house() && who == Kind::Pony && !std::mem::replace(&mut p.scared, true);
                let scare = self.st.cfg.pet.fright && (sure || frightens(who, util::random()));
                let scare = scare.then(|| (now + Duration::from_millis(1000 + (util::random() % 2500) as u64), false));
                p.game = Some(Play { game: Game::new(who), began: now, pressed: None, scare });
            }
            PetDo::Press => {
                if self.st.pet.frightens().is_some() {
                    return;
                }
                let Some(g) = &mut self.st.pet.game else { return };
                let mut secs = g.began.elapsed().as_secs_f32();
                let Some(hit) = g.game.press(secs) else { return };
                if let Some(next) = g.game.skip(secs) {
                    g.began -= Duration::from_secs_f32(next - secs);
                    secs = next;
                }
                g.pressed = Some((secs, hit));
                if hit {
                    self.st.pet.pops.push((now, Pop::Heart(0.5)));
                }
                self.speak(if hit { Why::Caught } else { Why::Missed });
            }
        }
        self.later(Tick::Pet, 0);
        self.changed();
    }
    /// The pointer is not over the pet any more, and it goes on where it stood.
    pub fn lift_hand(&mut self) {
        let p = &mut self.st.pet;
        if let Some(t) = p.still.take() {
            p.waited += t.elapsed();
        }
        if p.paw.take().is_some() {
            self.dirty |= topic::PET;
        }
        crate::win::no_cursor(false);
    }
    /// The hand is here now, from the left side of the pet to the right.
    pub fn stroke(&mut self, x: f32) {
        let p = &mut self.st.pet;
        if p.game.is_some() || !p.home.has(p.shown()) {
            return;
        }
        // Whoever comes with the arrow keys begins in the middle each time.
        let far = (x - p.hand.replace(x).unwrap_or(0.5)).abs().min(0.25);
        p.home.rub(far);
        p.stroked = Some(Instant::now());
        p.far += far;
        if p.far >= 0.6 {
            p.far = 0.0;
            p.pops.push((Instant::now(), Pop::Heart(x)));
            if p.says.is_none() {
                self.speak(Why::Rubbed);
            }
        }
        self.later(Tick::Pet, 0);
        self.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_pet_has_something_to_say_and_keeps_it_short() {
        for why in WHYS {
            for who in Kind::ALL {
                let v = lines(who, why);
                assert!(!v.is_empty() && v.iter().all(|l| l.chars().count() <= 42), "{who:?} {why:?}");
            }
        }
    }
}
