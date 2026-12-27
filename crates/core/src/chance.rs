//! Leaving it to chance: a wheel, dice, a coin, cards and passwords. The numbers come from outside, so that
//! Windows can make them good and the tests can make them known.
use serde::{Deserialize, Serialize};

/// What the randomizer shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    #[default]
    Wheel,
    Dice,
    Coin,
    Tarot,
    Password,
}
impl Way {
    pub const ALL: [Way; 5] = [Way::Wheel, Way::Dice, Way::Coin, Way::Tarot, Way::Password];
}

/// One of `n`, each as likely as the others.
pub fn below(n: usize, next: &mut impl FnMut() -> u32) -> usize {
    let n = n.max(1) as u64;
    // The last, incomplete round of `n` would favour the small numbers.
    let whole = (1u64 << 32) / n * n;
    loop {
        let x = next() as u64;
        if x < whole {
            return (x % n) as usize;
        }
    }
}
/// `k` different ones of `n`, in the order they were drawn.
pub fn draw(n: usize, k: usize, next: &mut impl FnMut() -> u32) -> Vec<usize> {
    let mut left: Vec<usize> = (0..n).collect();
    (0..k.min(n)).map(|_| left.remove(below(left.len(), next))).collect()
}

/// More than that could not be told apart.
pub const MOST: usize = 60;
const LONGEST: usize = 60;
/// Put what was typed on the wheel: one option, or several between commas. What is on it already
/// is not added again, or it would have two chances. Whether anything was added.
pub fn add(options: &mut Vec<String>, typed: &str) -> bool {
    let before = options.len();
    for t in typed.split([',', ';', '\n']) {
        let t: String = t.trim().chars().take(LONGEST).collect();
        if !t.is_empty() && options.len() < MOST && !options.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            options.push(t);
        }
    }
    options.len() > before
}

/// Which of `n` options is under the pointer at the top, once the wheel is turned clockwise by so many degrees.
pub fn under(n: usize, degrees: f32) -> usize {
    ((-degrees / 360.0).rem_euclid(1.0) * n as f32) as usize % n.max(1)
}
/// How far the wheel has to turn from where it is, after some whole turns, to stop at `winner`.
/// `part`, 0–1, is where in its sector: never so close to a border that one could argue.
pub fn landing(n: usize, winner: usize, part: f32, from: f32, turns: u32) -> f32 {
    let at = (winner as f32 + 0.12 + 0.76 * part.clamp(0.0, 1.0)) / n.max(1) as f32;
    let rest = (-at * 360.0 - from).rem_euclid(360.0);
    from + turns as f32 * 360.0 + rest
}

pub const SIDES: [u8; 6] = [4, 6, 8, 10, 12, 20];
pub const DICE: u8 = 12;
pub fn roll(count: u8, sides: u8, next: &mut impl FnMut() -> u32) -> Vec<u8> {
    (0..count).map(|_| below(sides as usize, next) as u8 + 1).collect()
}

const SMALL: &str = "abcdefghijklmnopqrstuvwxyz";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!@#$%^&*()-_=+[]{}|;:,.?/~";
/// Easily taken for each other.
const ALIKE: &str = "0Oo1lIi|";
pub const LENGTHS: (u8, u8) = (8, 64);

/// What a password is to be made of. Small letters are always in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub length: u8,
    pub capitals: bool,
    pub digits: bool,
    pub symbols: bool,
    /// Leave out what is easily taken for something else.
    pub clear: bool,
}
impl Default for Recipe {
    fn default() -> Self {
        Self { length: 20, capitals: true, digits: true, symbols: true, clear: true }
    }
}
impl Recipe {
    fn kinds(&self) -> Vec<Vec<char>> {
        let all = [(true, SMALL.to_string()), (self.capitals, SMALL.to_uppercase()), (self.digits, DIGITS.into()), (self.symbols, SYMBOLS.into())];
        all.into_iter().filter(|k| k.0).map(|k| k.1.chars().filter(|c| !self.clear || !ALIKE.contains(*c)).collect()).collect()
    }
    pub fn pool(&self) -> Vec<char> {
        self.kinds().concat()
    }
    /// Every password with at least one of each kind is as likely as any other.
    pub fn make(&self, next: &mut impl FnMut() -> u32) -> String {
        let (kinds, pool) = (self.kinds(), self.pool());
        let n = self.length.clamp(LENGTHS.0, LENGTHS.1);
        loop {
            let s: String = (0..n).map(|_| pool[below(pool.len(), next)]).collect();
            if kinds.iter().all(|k| s.contains(|c| k.contains(&c))) {
                return s;
            }
        }
    }
    /// How many times one would have to double the guesses.
    pub fn bits(&self) -> u32 {
        (self.length as f32 * (self.pool().len() as f32).log2()) as u32
    }
}

/// What the randomizer remembers. A password is never part of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RandomCfg {
    pub tab: Way,
    pub options: Vec<String>,
    pub dice: u8,
    pub sides: u8,
    pub password: Recipe,
    /// Whether things spin, roll and turn over, whatever Windows says about animations: here they are half the point.
    pub animate: bool,
}
impl Default for RandomCfg {
    fn default() -> Self {
        Self { tab: Way::Wheel, options: vec![], dice: 2, sides: 6, password: Recipe::default(), animate: true }
    }
}
impl RandomCfg {
    pub fn repair(&mut self) {
        let typed = std::mem::take(&mut self.options);
        typed.iter().for_each(|o| {
            // A comma that got in by hand stays part of its option.
            if !o.trim().is_empty() && self.options.len() < MOST && !self.options.iter().any(|x| x.to_lowercase() == o.to_lowercase()) {
                self.options.push(o.clone())
            }
        });
        self.dice = self.dice.clamp(1, DICE);
        if !SIDES.contains(&self.sides) {
            self.sides = 6;
        }
        self.password.length = self.password.length.clamp(LENGTHS.0, LENGTHS.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Known numbers that behave like random ones.
    fn source() -> impl FnMut() -> u32 {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 32) as u32
        }
    }
    #[test]
    fn everyone_has_the_same_chance() {
        let mut next = source();
        for n in [2, 3, 7, 20] {
            let mut hits = vec![0i32; n];
            (0..n * 10_000).for_each(|_| hits[below(n, &mut next)] += 1);
            assert!(hits.iter().all(|h| (h - 10_000).abs() < 500), "{n}: {hits:?}");
        }
        // 2^32 leaves one over when divided by three; that one is drawn again.
        let mut few = [u32::MAX, 4].into_iter();
        assert_eq!(below(3, &mut || few.next().unwrap()), 1);
        assert_eq!(below(1, &mut next), 0);
    }
    #[test]
    fn cards_are_different() {
        let mut next = source();
        for _ in 0..500 {
            let mut v = draw(78, 3, &mut next);
            assert!(v.len() == 3 && v.iter().all(|c| *c < 78));
            v.sort();
            v.dedup();
            assert_eq!(v.len(), 3);
        }
        assert_eq!(draw(2, 3, &mut next).len(), 2, "a deck of two has no third card");
    }
    #[test]
    fn the_wheel_stops_at_the_winner() {
        let mut next = source();
        for n in 1..=MOST {
            let mut angle = 0.0;
            for w in 0..n {
                let to = landing(n, w, (next() % 101) as f32 / 100.0, angle, 5);
                assert!((1800.0..=2160.0).contains(&(to - angle)));
                assert_eq!(under(n, to), w, "{n} options, turned by {to}");
                angle = to % 360.0;
                assert_eq!(under(n, angle), w);
            }
        }
    }
    #[test]
    fn options_come_one_by_one_or_together() {
        let mut o = vec![];
        assert!(add(&mut o, " Pizza "));
        assert!(add(&mut o, "Sushi, pizza,, Tacos;Soup"));
        assert_eq!(o, ["Pizza", "Sushi", "Tacos", "Soup"]);
        assert!(!add(&mut o, "  ,SOUP"));
        add(&mut o, &(0..100).map(|n| n.to_string()).collect::<Vec<_>>().join(","));
        assert_eq!(o.len(), MOST);
        let mut c = RandomCfg { options: vec!["a".into(), "A".into(), " ".into(), "b, c".into()], dice: 0, sides: 7, ..Default::default() };
        c.password.length = 200;
        c.repair();
        assert_eq!((c.options, c.dice, c.sides, c.password.length), (vec!["a".to_string(), "b, c".into()], 1, 6, 64));
    }
    #[test]
    fn dice_show_what_they_have() {
        let mut next = source();
        for s in SIDES {
            let v = roll(DICE, s, &mut next);
            assert_eq!(v.len(), DICE as usize);
            let many: std::collections::BTreeSet<u8> = (0..200).flat_map(|_| roll(DICE, s, &mut next)).collect();
            assert_eq!(many, (1..=s).collect());
        }
    }
    #[test]
    fn passwords_keep_to_the_recipe() {
        let mut next = source();
        for m in 0..16u8 {
            let r = Recipe { length: 8 + m, capitals: m & 1 > 0, digits: m & 2 > 0, symbols: m & 4 > 0, clear: m & 8 > 0 };
            for _ in 0..200 {
                let p = r.make(&mut next);
                assert_eq!(p.len(), 8 + m as usize);
                assert!(p.contains(|c: char| c.is_ascii_lowercase()));
                assert_eq!(p.contains(|c: char| c.is_ascii_uppercase()), r.capitals, "{p}");
                assert_eq!(p.contains(|c: char| c.is_ascii_digit()), r.digits, "{p}");
                assert_eq!(p.contains(|c: char| SYMBOLS.contains(c)), r.symbols, "{p}");
                assert!(!r.clear || !p.contains(|c| ALIKE.contains(c)), "{p}");
            }
        }
        assert!(Recipe::default().bits() > 120);
    }
}
