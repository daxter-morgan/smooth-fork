//! Things that come round: an oil change, the dentist, a filter. Each has its next day and, mostly, comes again
//! after some days, weeks, months or years until it is switched off.
use crate::date::{Date, DAY};
use crate::i18n::{plural, tr};
use crate::quickadd;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}
impl Unit {
    pub const ALL: [Unit; 4] = [Unit::Day, Unit::Week, Unit::Month, Unit::Year];
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Every {
    pub n: u32,
    pub unit: Unit,
}
impl Every {
    pub fn new(n: u32, unit: Unit) -> Every {
        Every { n: n.clamp(1, 999), unit }
    }
    /// The `k`th time after `first`. Counted from there, so that the 31st does not turn into the 28th for good.
    fn after(&self, first: Date, k: u32) -> Date {
        let n = self.n as i64 * k as i64;
        match self.unit {
            Unit::Day => first.add(n),
            Unit::Week => first.add(n * 7),
            Unit::Month => first.add_months(n as i32),
            Unit::Year => first.add_months(n as i32 * 12),
        }
    }
    fn days(&self) -> i64 {
        self.n as i64
            * match self.unit {
                Unit::Day => 1,
                Unit::Week => 7,
                Unit::Month => 30,
                Unit::Year => 365,
            }
    }
    /// `every 3 months`.
    pub fn words(&self) -> String {
        if self.n == 1 {
            return match self.unit {
                Unit::Day => tr("every day"),
                Unit::Week => tr("every week"),
                Unit::Month => tr("every month"),
                Unit::Year => tr("every year"),
            }
            .into();
        }
        format!("{} {}", tr("every"), count(self.n as u64, self.unit))
    }
}
fn count(n: u64, unit: Unit) -> String {
    match unit {
        Unit::Day => plural(n, "day", "days", ["dzień", "dni", "dni"]),
        Unit::Week => plural(n, "week", "weeks", ["tydzień", "tygodnie", "tygodni"]),
        Unit::Month => plural(n, "month", "months", ["miesiąc", "miesiące", "miesięcy"]),
        Unit::Year => plural(n, "year", "years", ["rok", "lata", "lat"]),
    }
}
/// How far away a day is: `today`, `in 3 weeks`, `2 days late`.
pub fn away(days: i64) -> String {
    let long = |d: i64| match d {
        ..14 => count(d as u64, Unit::Day),
        14..60 => count((d as u64 + 3) / 7, Unit::Week),
        _ => count((d as u64 * 2 + 30) / 61, Unit::Month),
    };
    match days {
        ..0 => tr("{} late").replace("{}", &long(-days)),
        0 => tr("today").into(),
        1 => tr("tomorrow").into(),
        _ => format!("{} {}", tr("in"), long(days)),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Due {
    pub title: String,
    pub first: Date,
    /// Minutes after midnight, if it has a time.
    #[serde(default)]
    pub minutes: Option<i64>,
    #[serde(default)]
    pub repeat: Option<Every>,
    /// How many times are behind us.
    #[serde(default)]
    pub past: u32,
    /// Say so this many days before.
    #[serde(default)]
    pub ahead: i64,
    pub on: bool,
    /// The day it was last mentioned.
    #[serde(default)]
    pub told: Option<Date>,
}
impl Due {
    pub fn next(&self) -> Date {
        self.repeat.map_or(self.first, |r| r.after(self.first, self.past))
    }
    pub fn left(&self, today: Date) -> i64 {
        self.next().days() - today.days()
    }
    /// Whether it is in the calendar on that day: this time and all to come.
    pub fn on_day(&self, day: Date) -> bool {
        let next = self.next();
        if !self.on || day < next {
            return false;
        }
        let Some(r) = self.repeat else { return day == next };
        let k = match r.unit {
            Unit::Day | Unit::Week => (day.days() - self.first.days()) / r.days(),
            Unit::Month | Unit::Year => {
                let months = (day.y as i64 * 12 + day.m as i64) - (self.first.y as i64 * 12 + self.first.m as i64);
                months / (r.n as i64 * if r.unit == Unit::Year { 12 } else { 1 })
            }
        };
        u32::try_from(k).is_ok_and(|k| r.after(self.first, k) == day)
    }
    /// From when until when, in local seconds; a whole day if it has no time.
    pub fn times(&self, day: Date) -> (i64, i64) {
        match self.minutes {
            Some(m) => (day.at(m), day.at(m)),
            None => (day.at(0), day.at(0) + DAY),
        }
    }
    /// Done: the next time that is still to come. What does not come again is switched off.
    pub fn done(&mut self, today: Date) {
        self.told = None;
        if self.repeat.is_none() {
            self.on = false;
            return;
        }
        self.past += 1;
        self.catch_up(today.add(1));
    }
    fn catch_up(&mut self, from: Date) {
        let Some(r) = self.repeat else { return };
        // Nearly there at once, for something that lay around for years.
        let behind = (from.days() - self.next().days()) / (r.days() + r.days() / 28 + 1);
        self.past += behind.max(0) as u32;
        while self.next() < from {
            self.past += 1;
        }
    }
    pub fn flip(&mut self, today: Date) {
        self.on ^= true;
        self.told = None;
        if self.on {
            self.catch_up(today);
        }
    }
    /// The next day stays, whatever changes about the ones after it.
    fn settle(&mut self) {
        (self.first, self.past, self.told) = (self.next(), 0, None);
    }
    pub fn set_repeat(&mut self, r: Option<Every>) {
        self.settle();
        self.repeat = r;
    }
    pub fn shift(&mut self, days: i64) {
        self.settle();
        self.first = self.first.add(days);
    }
    /// Whether to say something today: once ahead of time, then every day from the day itself until it is done.
    pub fn speaks(&self, today: Date) -> bool {
        let left = self.left(today);
        let new = match self.told {
            None => true,
            Some(t) if left <= 0 => t != today,
            Some(t) => t < self.next().add(-self.ahead),
        };
        self.on && left <= self.ahead && new
    }
}

const UNITS: [(&[&str], Unit); 4] = [
    (&["day", "days", "dzień", "dzien", "dni"], Unit::Day),
    (&["week", "weeks", "tydzień", "tydzien", "tygodnie", "tygodni"], Unit::Week),
    (&["month", "months", "miesiąc", "miesiac", "miesiące", "miesiace", "miesięcy", "miesiecy"], Unit::Month),
    (&["year", "years", "rok", "lata", "lat"], Unit::Year),
];
const MONTHS: [&[&str]; 12] = [
    &["january", "jan", "stycznia"],
    &["february", "feb", "lutego"],
    &["march", "mar", "marca"],
    &["april", "apr", "kwietnia"],
    &["may", "maja"],
    &["june", "jun", "czerwca"],
    &["july", "jul", "lipca"],
    &["august", "aug", "sierpnia"],
    &["september", "sep", "sept", "września", "wrzesnia"],
    &["october", "oct", "października", "pazdziernika"],
    &["november", "nov", "listopada"],
    &["december", "dec", "grudnia"],
];
fn unit(s: &str) -> Option<Unit> {
    UNITS.iter().find(|u| u.0.contains(&s)).map(|u| u.1)
}
/// `3 months`, `month`, and how many words that was.
fn amount(w: &[String]) -> Option<(Every, usize)> {
    if let Some(u) = w.first().and_then(|s| unit(s)) {
        return Some((Every::new(1, u), 1));
    }
    let n = match w.first()?.as_str() {
        "a" | "an" | "one" => 1,
        s => s.parse().ok().filter(|n| (1..=999).contains(n))?,
    };
    Some((Every::new(n, unit(w.get(1)?)?), 2))
}
/// `14 March`, `March 14`: the next one there is.
fn named(a: &str, b: &str, today: Date) -> Option<Date> {
    let month = |s: &str| MONTHS.iter().position(|m| m.contains(&s)).map(|m| m as u8 + 1);
    let (d, m) = match (month(a), month(b)) {
        (Some(m), _) => (b, m),
        (_, Some(m)) => (a, m),
        _ => return None,
    };
    let d: u8 = d.trim_end_matches(|c: char| c.is_alphabetic() || c == '.').parse().ok()?;
    // The 29th of February may take a while.
    (0..=8).map(|y| Date::new(today.y + y, m, d)).find(|x| d >= 1 && d <= x.month_len() && *x >= today)
}

/// `Oil change in 3 months`, `Dentist 14 March 15:00`, `Filter every 6 weeks`, `Passport 2027-05-01`. Everything
/// comes round: as often as it says, or else after the same while again, or else as `usual`; unless the last word is `once`.
pub fn parse(text: &str, today: Date, usual: Every) -> Option<Due> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let low: Vec<String> = words.iter().map(|w| w.trim_matches([',', ';']).to_lowercase()).collect();
    let (mut rest, mut first, mut gap, mut repeat, mut once) = (vec![], None, None, None, false);
    let mut i = 0;
    while i < words.len() {
        let w = low[i].as_str();
        let after = |k: usize| low.get(i + k).map_or("", |s| s.as_str());
        if let ("every" | "each" | "co", Some((e, n))) = (w, amount(&low[i + 1..])) {
            repeat = Some(e);
            i += n + 1;
        } else if let ("in" | "za", Some((e, n))) = (w, amount(&low[i + 1..])) {
            gap = Some(e);
            i += n + 1;
        } else if let Some(d) = Date::parse(w).filter(|_| w.len() == 10) {
            first = Some(d);
            i += 1;
        } else if let Some(d) = named(w, after(1), today) {
            first = Some(d);
            i += 2;
        } else if ["on", "at", "dnia"].contains(&w) && (named(after(1), after(2), today).is_some() || after(1).len() == 10 && Date::parse(after(1)).is_some()) {
            i += 1;
        } else if ["once", "raz"].contains(&w) && i + 1 == words.len() && i > 0 {
            once = true;
            i += 1;
        } else {
            rest.push(words[i]);
            i += 1;
        }
    }
    let q = quickadd::parse(&rest.join(" "), today)?;
    let said = q.day != today || q.minutes.is_some() || low.iter().any(|w| ["today", "dzisiaj", "dziś", "dzis"].contains(&w.as_str()));
    let first = first.or(gap.map(|g| g.after(today, 1))).or(said.then_some(q.day));
    let repeat = repeat.or(gap).unwrap_or(usual);
    let first = first.unwrap_or_else(|| repeat.after(today, 1));
    let ahead = match first.days() - today.days() {
        21.. => 3,
        2.. => 1,
        _ => 0,
    };
    Some(Due { title: q.title, first, minutes: q.minutes, repeat: (!once).then_some(repeat), past: 0, ahead, on: true, told: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    const TODAY: Date = Date { y: 2026, m: 12, d: 24 }; // Thursday
    const MONTHLY: Every = Every { n: 1, unit: Unit::Month };
    fn due(s: &str) -> Due {
        parse(s, TODAY, MONTHLY).unwrap()
    }
    #[test]
    fn understands() {
        let months = |n| Some(Every::new(n, Unit::Month));
        for (s, title, first, repeat, minutes) in [
            ("Oil change in 3 months", "Oil change", Date::new(2027, 3, 24), months(3), None),
            ("Oil change in 3 months once", "Oil change", Date::new(2027, 3, 24), None, None),
            ("Dentist 14 March 15:00", "Dentist", Date::new(2027, 3, 14), months(1), Some(900)),
            ("Dentist 14 March 15:00 once", "Dentist", Date::new(2027, 3, 14), None, Some(900)),
            ("Dentist on March 14th at 3 pm every year", "Dentist", Date::new(2027, 3, 14), Some(Every::new(1, Unit::Year)), Some(900)),
            ("Filter every 6 weeks", "Filter", Date::new(2027, 2, 4), Some(Every::new(6, Unit::Week)), None),
            ("Passport 2027-05-01", "Passport", Date::new(2027, 5, 1), months(1), None),
            ("Rent", "Rent", Date::new(2027, 1, 24), months(1), None),
            ("Doctor on Friday", "Doctor", TODAY.add(1), months(1), None),
            ("Wymiana oleju za 6 miesięcy", "Wymiana oleju", Date::new(2027, 6, 24), months(6), None),
            ("Check in with Sam in a week", "Check in with Sam", TODAY.add(7), Some(Every::new(1, Unit::Week)), None),
            ("May flowers", "May flowers", Date::new(2027, 1, 24), months(1), None),
        ] {
            let d = due(s);
            assert_eq!((d.title.as_str(), d.first, d.repeat, d.minutes), (title, first, repeat, minutes), "{s}");
        }
        assert!(parse("in 3 months", TODAY, MONTHLY).is_none() && parse(" ", TODAY, MONTHLY).is_none());
    }
    #[test]
    fn the_31st_stays_the_31st() {
        let mut d = Due { first: Date::new(2027, 1, 31), ..due("Rent") };
        let days = [Date::new(2027, 1, 31), Date::new(2027, 2, 28), Date::new(2027, 3, 31), Date::new(2027, 4, 30)];
        let found: Vec<Date> = (0..95).map(|i| Date::new(2027, 1, 28).add(i)).filter(|x| d.on_day(*x)).collect();
        assert_eq!(found, days);
        d.done(Date::new(2027, 1, 31));
        assert_eq!(d.next(), days[1]);
        assert!(!d.on_day(days[0]) && d.on_day(days[2]), "what is done leaves the calendar");
    }
    #[test]
    fn every_way_to_repeat_is_in_the_calendar() {
        for u in Unit::ALL {
            for n in [1, 2, 5] {
                let e = Every::new(n, u);
                let d = Due { first: TODAY, repeat: Some(e), ..due("X") };
                for k in 0..6 {
                    assert!(d.on_day(e.after(TODAY, k)), "{e:?} {k}");
                }
                assert_eq!((0..e.days() * 3).filter(|i| d.on_day(TODAY.add(*i))).count(), 3, "{e:?}");
            }
        }
    }
    #[test]
    fn done_goes_past_what_was_missed() {
        let mut d = Due { first: Date::new(2020, 1, 15), ..due("Rent") };
        d.done(TODAY);
        assert_eq!(d.next(), Date::new(2027, 1, 15));
        let mut d = due("Water the plants every 3 days");
        d.done(TODAY);
        assert_eq!(d.next(), TODAY.add(6), "done early: the one after");
        let mut d = due("Doctor on Friday once");
        d.done(TODAY);
        assert!(!d.on && !d.on_day(TODAY.add(1)));
    }
    #[test]
    fn it_speaks_until_it_is_done() {
        let mut d = Due { first: TODAY.add(5), ahead: 3, ..due("Rent") };
        let mut said = vec![];
        for i in 0..8 {
            if d.speaks(TODAY.add(i)) {
                d.told = Some(TODAY.add(i));
                said.push(i);
            }
        }
        assert_eq!(said, [2, 5, 6, 7]);
        d.flip(TODAY.add(7));
        assert!(!d.speaks(TODAY.add(8)) && !d.on_day(d.next()));
        d.flip(TODAY.add(8));
        assert!(d.next() >= TODAY.add(8));
    }
    #[test]
    fn a_change_keeps_the_next_day() {
        let mut d = due("Rent");
        d.done(d.next());
        let next = d.next();
        d.set_repeat(Some(Every::new(2, Unit::Week)));
        assert_eq!((d.next(), d.past), (next, 0));
        d.shift(-1);
        assert_eq!(d.next(), next.add(-1));
    }
    #[test]
    fn words() {
        assert_eq!([0, 1, 13, 21, 90, -1, -20].map(away), ["today", "tomorrow", "in 13 days", "in 3 weeks", "in 3 months", "1 day late", "3 weeks late"]);
        assert_eq!((MONTHLY.words(), Every::new(3, Unit::Week).words()), ("every month".into(), "every 3 weeks".into()));
    }
}
