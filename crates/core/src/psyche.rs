//! What stands above an entry of the journal: a word for the day, the sun among the signs, the moon.
//! All of it is worked out here; nobody is asked.
use crate::date::Date;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Word {
    pub word: &'static str,
    pub kind: &'static str,
    pub meaning: &'static str,
}
fn words() -> Vec<Word> {
    let one = |l: &'static str| {
        let mut p = l.splitn(3, '|');
        Some(Word { word: p.next()?, kind: p.next()?, meaning: p.next()? })
    };
    include_str!("words.txt").lines().filter_map(one).collect()
}
/// The same all day, and every word once before one comes back.
pub fn word(day: Date) -> Word {
    let w = words();
    // Not in the order of the alphabet: 89 is prime, so it meets all of them.
    w[(day.days() * 89).rem_euclid(w.len() as i64) as usize]
}

/// Which card of a deck a day draws. By chance, but the same all day.
pub fn draw(day: Date, cards: usize) -> Option<usize> {
    // splitmix64: neighbouring days have nothing in common.
    let mut x = (day.days() as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (cards > 0).then(|| ((x ^ (x >> 31)) % cards as u64) as usize)
}
/// Whether a file can be a card.
pub fn is_card(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(n, k)| !n.is_empty() && ["png", "jpg", "jpeg", "webp", "bmp"].contains(&k.to_lowercase().as_str()))
}
/// `07 The_Chariot.png` is The Chariot. A name that is only a number stays.
pub fn card_name(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |x| x.0).replace('_', " ");
    let name = stem.trim_start_matches(|c: char| c.is_ascii_digit() || " -.".contains(c)).trim();
    if name.is_empty() { stem.trim() } else { name }.to_string()
}
/// What a card of the classic deck stands for, or who the saint on it was.
pub fn card_meaning(name: &str) -> Option<&'static str> {
    let all = include_str!("cards.txt").lines().chain(include_str!("saints.txt").lines());
    all.filter_map(|l| l.split_once('|')).find(|c| c.0.eq_ignore_ascii_case(name)).map(|c| c.1)
}

/// Days since noon of the 1st of January 2000.
fn since(utc: i64) -> f64 {
    (utc - 946_728_000) as f64 / 86400.0
}
fn sin(deg: f64) -> f64 {
    deg.to_radians().sin()
}
/// Where the sun stands along its yearly way: 0 at the March equinox, 90 at the June solstice.
pub fn sun(utc: i64) -> f64 {
    let d = since(utc);
    let g = 357.529 + 0.985_600_28 * d;
    (280.459 + 0.985_647_36 * d + 1.915 * sin(g) + 0.020 * sin(2.0 * g)).rem_euclid(360.0)
}
/// How far the moon has got ahead of the sun: 0 when it is new, 180 when it is full. The biggest terms of
/// Meeus are enough for the right day.
pub fn ahead(utc: i64) -> f64 {
    let d = since(utc);
    let lead = 297.850 + 12.190_749_117 * d;
    let (sun, moon) = (357.529 + 0.985_600_28 * d, 134.963 + 13.064_992_950 * d);
    let far = 93.272 + 13.229_350_240 * d;
    let bent = 6.289 * sin(moon) + 1.274 * sin(2.0 * lead - moon) + 0.658 * sin(2.0 * lead) + 0.214 * sin(2.0 * moon) - 2.100 * sin(sun) - 0.114 * sin(2.0 * far);
    (lead + bent).rem_euclid(360.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moon {
    /// 0 new, 2 first quarter, 4 full, 6 last quarter; what lies between them is odd.
    pub phase: usize,
    /// How much of it is lit, 0–1.
    pub lit: f64,
    /// Days until it is new or full, and whether it is full then. 0 is today.
    pub next: (i64, bool),
}
fn phase(day: Date, midnight: &dyn Fn(Date) -> i64) -> usize {
    let quarter = |d: Date| (ahead(midnight(d)) / 90.0) as usize % 4;
    let (now, then) = (quarter(day), quarter(day.add(1)));
    // The four named moments are moments, and belong to the day they fall on.
    if now != then {
        then * 2
    } else {
        now * 2 + 1
    }
}
/// `midnight` tells when a day begins here, in seconds of UTC.
pub fn moon(day: Date, midnight: &dyn Fn(Date) -> i64) -> Moon {
    let next = (0..32).find_map(|n| match phase(day.add(n), midnight) {
        0 => Some((n, false)),
        4 => Some((n, true)),
        _ => None,
    });
    let lit = (1.0 - ahead(midnight(day) + 43200).to_radians().cos()) / 2.0;
    Moon { phase: phase(day, midnight), lit, next: next.unwrap_or((0, false)) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// Of the zodiac: 0 is Aries.
    pub sign: usize,
    /// Days until the next equinox or solstice. 0 is today.
    pub turn: i64,
    /// Which one: 0 March, 1 June, 2 September, 3 December.
    pub season: usize,
}
pub fn sky(day: Date, midnight: &dyn Fn(Date) -> i64) -> Sun {
    let quarter = |d: Date| (sun(midnight(d)) / 90.0) as usize % 4;
    let turn = (0..100).find(|n| quarter(day.add(*n)) != quarter(day.add(n + 1))).unwrap_or(0);
    Sun { sign: (sun(midnight(day) + 43200) / 30.0) as usize % 12, turn, season: quarter(day.add(turn + 1)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn utc(d: Date) -> i64 {
        d.at(0)
    }
    #[test]
    fn a_deck_is_drawn_from_fairly() {
        let start = Date::new(2026, 1, 1);
        let mut seen = [0; 78];
        (0..7800).for_each(|n| seen[draw(start.add(n), 78).unwrap()] += 1);
        assert!(seen.iter().all(|n| (60..145).contains(n)), "{seen:?}");
        assert_eq!(draw(start, 78), draw(start, 78));
        assert_eq!((draw(start, 1), draw(start, 0)), (Some(0), None));
    }
    #[test]
    fn cards_are_named_after_their_files() {
        for (f, n) in [("07 The Chariot.jpg", "The Chariot"), ("the_moon.PNG", "the moon"), ("12.png", "12"), ("3-of-owls.png", "of-owls"), ("Owl.v2.png", "Owl.v2")] {
            assert_eq!(card_name(f), n);
        }
        assert!(is_card("a.PNG") && !is_card("a.txt") && !is_card(".png") && !is_card("png"));
        assert!(card_meaning("the moon").is_some() && card_meaning("The Owl").is_none());
    }
    #[test]
    fn known_moons() {
        // Eclipses happen at a new or a full moon, and their times are well known.
        for (y, m, d, minutes, full) in
            [(2017, 8, 21, 18 * 60 + 30, false), (2024, 4, 8, 18 * 60 + 21, false), (2025, 3, 14, 6 * 60 + 55, true), (2026, 3, 3, 11 * 60 + 38, true), (2026, 8, 12, 17 * 60 + 37, false)]
        {
            let day = Date::new(y, m, d);
            let a = ahead(day.at(minutes));
            let off = if full { a - 180.0 } else { (a + 180.0).rem_euclid(360.0) - 180.0 };
            assert!(off.abs() < 0.6, "{} {off}", day.key());
            let x = moon(day, &utc);
            assert_eq!((x.phase, x.next), (if full { 4 } else { 0 }, (0, full)), "{}", day.key());
            assert!(if full { x.lit > 0.99 } else { x.lit < 0.01 });
        }
    }
    #[test]
    fn a_month_has_every_phase() {
        let start = Date::new(2026, 8, 12);
        let mut all: Vec<usize> = (0..29).map(|n| moon(start.add(n), &utc).phase).collect();
        all.dedup();
        assert_eq!(all, [0, 1, 2, 3, 4, 5, 6, 7]);
    }
    #[test]
    fn the_sun_turns_on_time() {
        for (m, d, season) in [(3, 20, 0), (6, 21, 1), (9, 23, 2), (12, 21, 3)] {
            let s = sky(Date::new(2026, m, d), &utc);
            assert_eq!((s.turn, s.season), (0, season), "{m}");
        }
        let s = sky(Date::new(2026, 12, 26), &utc);
        assert_eq!((s.sign, s.season, s.turn), (9, 0, 84), "Capricorn, and spring on the 20th of March");
        assert_eq!(sky(Date::new(2026, 8, 1), &utc).sign, 4, "Leo");
    }
    #[test]
    fn words_do_not_repeat() {
        let all = words();
        assert_eq!(all.len(), include_str!("words.txt").lines().count(), "every line has three parts");
        let day = Date::new(2026, 12, 26);
        let seen: std::collections::BTreeSet<&str> = (0..all.len() as i64).map(|n| word(day.add(n)).word).collect();
        assert_eq!(seen.len(), all.len());
    }
}
