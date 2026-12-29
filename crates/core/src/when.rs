//! Writes a moment the way a format string of Microsoft's says, as .NET, PowerShell and Excel's kin know them:
//! `dddd, MMMM d, yyyy h:mm tt`. Letters alone stand for ready-made ones. What means nothing is written as it is.
use crate::date::{Date, DAY};
use crate::i18n::{DAYS, DAYS_PL, MONTHS, MONTHS_PL, MONTHS_PL_NOM, SHORT_PL};

/// Longer ones are cut, or the bar would have room for nothing else.
pub const LONGEST: usize = 80;
/// To choose from. An empty one leaves it to Smooth.
pub const READY: [&str; 13] = [
    "h:mm tt",
    "HH:mm",
    "h:mm:ss tt",
    "HH:mm:ss",
    "ddd h:mm tt",
    "ddd HH:mm",
    "ddd, MMM d  h:mm tt",
    "ddd d MMM  HH:mm",
    "dddd, MMMM d  h:mm tt",
    "M/d/yyyy h:mm tt",
    "dd/MM/yyyy HH:mm",
    "dd.MM.yyyy HH:mm",
    "yyyy-MM-dd HH:mm",
];
const MONTHS_PL_SHORT: [&str; 12] = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct When {
    /// Local time in seconds, and the milliseconds after them.
    pub secs: i64,
    pub ms: u32,
    /// How far local time is ahead of UTC, in minutes.
    pub ahead: i64,
}

enum Part {
    /// So many of one letter.
    Letter(char, usize),
    Text(String),
}
fn parts(f: &str) -> Vec<Part> {
    let mut v = vec![];
    let mut it = f.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' => v.extend(it.next().map(|c| Part::Text(c.into()))),
            '%' => {}
            '"' | '\'' => {
                let mut s = String::new();
                while let Some(x) = it.next().filter(|x| *x != c) {
                    // Inside quotes too a backslash keeps what follows it.
                    s.push(if x == '\\' { it.next().unwrap_or(x) } else { x });
                }
                v.push(Part::Text(s));
            }
            'd' | 'f' | 'F' | 'g' | 'h' | 'H' | 'K' | 'm' | 'M' | 's' | 't' | 'y' | 'z' => {
                let mut n = 1;
                while it.next_if_eq(&c).is_some() {
                    n += 1;
                }
                v.push(Part::Letter(c, n));
            }
            c if c.is_control() => v.push(Part::Text(" ".into())),
            c => v.push(Part::Text(c.into())),
        }
    }
    v
}
/// What a letter alone stands for, whether it wants UTC, and whether it is the same in every language.
fn ready(f: &str, polish: bool, h24: bool) -> (String, bool, bool) {
    let day = if polish { "d.MM.yyyy" } else { "M/d/yyyy" };
    let long = if polish { "dddd, d MMMM yyyy" } else { "dddd, MMMM d, yyyy" };
    let (short, full) = if h24 { ("HH:mm", "HH:mm:ss") } else { ("h:mm tt", "h:mm:ss tt") };
    let s = match f {
        "d" => day.into(),
        "D" => long.into(),
        "t" => short.into(),
        "T" => full.into(),
        "f" => format!("{long} {short}"),
        "F" | "U" => format!("{long} {full}"),
        "g" => format!("{day} {short}"),
        "G" => format!("{day} {full}"),
        "m" | "M" => if polish { "d MMMM" } else { "MMMM d" }.into(),
        "y" | "Y" => "MMMM yyyy".into(),
        "s" => "yyyy-MM-ddTHH:mm:ss".into(),
        "u" => "yyyy-MM-dd HH:mm:ss'Z'".into(),
        "o" | "O" => "yyyy-MM-ddTHH:mm:ss.fffffffK".into(),
        "r" | "R" => "ddd, dd MMM yyyy HH:mm:ss 'GMT'".into(),
        _ => f.into(),
    };
    (s, matches!(f, "U" | "u" | "r" | "R"), matches!(f, "r" | "R"))
}
/// It has to be written anew every second.
pub fn ticks(f: &str) -> bool {
    parts(&ready(f.trim(), false, true).0).iter().any(|p| matches!(p, Part::Letter('s' | 'f' | 'F', _)))
}
fn ahead(minutes: i64, n: usize) -> String {
    let (sign, m) = (if minutes < 0 { '-' } else { '+' }, minutes.abs());
    match n {
        1 => format!("{sign}{}", m / 60),
        2 => format!("{sign}{:02}", m / 60),
        _ => format!("{sign}{:02}:{:02}", m / 60, m % 60),
    }
}

pub fn write(f: &str, now: When, polish: bool, h24: bool) -> String {
    let (f, utc, plain) = ready(f.trim(), polish, h24);
    let (now, polish) = (if utc { When { secs: now.secs - now.ahead * 60, ..now } } else { now }, polish && !plain);
    let d = Date::of(now.secs);
    let s = now.secs.rem_euclid(DAY);
    let (h, min, sec) = (s / 3600, s / 60 % 60, s % 60);
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    let (week, month) = (d.weekday() % 7, (d.m.max(1) as usize - 1) % 12);
    let all = parts(&f);
    // Next to a day Polish says a month in another way.
    let beside = all.iter().any(|p| matches!(p, Part::Letter('d', 1 | 2)));
    let two = |v: i64, n: usize| if n == 1 { v.to_string() } else { format!("{v:02}") };
    let mut out = String::new();
    for p in all {
        let piece: String = match p {
            Part::Text(t) => t,
            Part::Letter('d', n @ (1 | 2)) => two(d.d.into(), n),
            Part::Letter('d', 3) => if polish { SHORT_PL[week] } else { &DAYS[week][..3] }.into(),
            Part::Letter('d', _) => if polish { DAYS_PL[week] } else { DAYS[week] }.into(),
            Part::Letter('M', n @ (1 | 2)) => two(d.m.into(), n),
            Part::Letter('M', 3) => if polish { MONTHS_PL_SHORT[month] } else { &MONTHS[month][..3] }.into(),
            Part::Letter('M', _) if polish && beside => MONTHS_PL[month].into(),
            Part::Letter('M', _) if polish => MONTHS_PL_NOM[month].to_lowercase(),
            Part::Letter('M', _) => MONTHS[month].into(),
            Part::Letter('y', n @ (1 | 2)) => two((d.y % 100).into(), n),
            Part::Letter('y', n) => format!("{:0n$}", d.y, n = n.min(9)),
            Part::Letter('h', n) => two(h12, n),
            Part::Letter('H', n) => two(h, n),
            Part::Letter('m', n) => two(min, n),
            Part::Letter('s', n) => two(sec, n),
            Part::Letter('t', 1) => if h < 12 { "A" } else { "P" }.into(),
            Part::Letter('t', _) => if h < 12 { "AM" } else { "PM" }.into(),
            Part::Letter('f', n) => format!("{:03}0000", now.ms.min(999))[..n.min(7)].into(),
            // The same without zeros at the end, and without the point before it if nothing is left.
            Part::Letter('F', n) => {
                let t = format!("{:03}0000", now.ms.min(999))[..n.min(7)].trim_end_matches('0').to_string();
                if t.is_empty() && out.ends_with('.') {
                    out.pop();
                }
                t
            }
            Part::Letter('g', _) => if polish { "n.e." } else { "A.D." }.into(),
            Part::Letter('K', _) => ahead(now.ahead, 3),
            Part::Letter('z', n) => ahead(now.ahead, n),
            Part::Letter(c, n) => c.to_string().repeat(n),
        };
        out += &piece;
    }
    out.trim().chars().take(LONGEST).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(f: &str) -> String {
        write(f, moment(), false, false)
    }
    /// Monday, five past three in the afternoon, two hours ahead of UTC.
    fn moment() -> When {
        When { secs: Date::new(2026, 6, 1).at(15 * 60 + 5) + 9, ms: 70, ahead: 120 }
    }
    #[test]
    fn letters_mean_what_microsoft_says() {
        for (f, want) in [
            ("d dd ddd dddd", "1 01 Mon Monday"),
            ("M MM MMM MMMM", "6 06 Jun June"),
            ("y yy yyyy", "26 26 2026"),
            ("h hh H HH m mm s ss", "3 03 15 15 5 05 9 09"),
            ("t tt", "P PM"),
            ("ss.fff", "09.070"),
            ("ss.FFF", "09.07"),
            ("z zz zzz", "+2 +02 +02:00"),
            ("dddd, MMMM d, yyyy h:mm tt", "Monday, June 1, 2026 3:05 PM"),
            ("'at' HH\\h \"d\"", "at 15h d"),
            ("%d", "1"),
            ("HH:mm 🌙", "15:05 🌙"),
            ("'open", "open"),
            ("", ""),
        ] {
            assert_eq!(at(f), want, "{f}");
        }
    }
    #[test]
    fn letters_alone_stand_for_whole_formats() {
        for (f, want) in [
            ("d", "6/1/2026"),
            ("g", "6/1/2026 3:05 PM"),
            ("F", "Monday, June 1, 2026 3:05:09 PM"),
            ("s", "2026-06-01T15:05:09"),
            ("u", "2026-06-01 13:05:09Z"),
            ("R", "Mon, 01 Jun 2026 13:05:09 GMT"),
            ("o", "2026-06-01T15:05:09.0700000+02:00"),
        ] {
            assert_eq!(at(f), want, "{f}");
        }
        assert_eq!(write("t", moment(), false, true), "15:05");
        assert_eq!(write("D", moment(), true, true), "poniedziałek, 1 czerwca 2026");
        assert_eq!(write("Y", moment(), true, true), "czerwiec 2026");
        assert_eq!(write("R", moment(), true, true), at("R"));
    }
    #[test]
    fn odd_hours() {
        let noon = |h: i64| write("h tt", When { secs: h * 3600, ms: 0, ahead: -210 }, false, false);
        assert_eq!([noon(0), noon(12), noon(23)], ["12 AM", "12 PM", "11 PM"]);
        assert_eq!(write("zzz", When { secs: 0, ms: 0, ahead: -210 }, false, false), "-03:30");
    }
    #[test]
    fn only_some_change_every_second() {
        assert!(["T", "HH:mm:ss", "s", "ss"].iter().all(|f| ticks(f)));
        assert!(["", "t", "HH:mm", "HH 'ss'", "\\s"].iter().all(|f| !ticks(f)));
        assert_eq!(at(&"y".repeat(500)).len(), 9);
        assert_eq!(at(&"dddd ".repeat(50)).chars().count(), LONGEST);
    }
}
