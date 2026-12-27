//! Learning a language in passing: a sentence that changes by itself, with what it means.
use crate::i18n::polish;

const TEXT: &str = include_str!("sentences.txt");
/// Those with sentences, by their codes.
pub fn languages() -> Vec<&'static str> {
    TEXT.lines().next().unwrap_or("").split('|').collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phrase {
    pub text: &'static str,
    /// In Latin letters, for those who cannot read the others yet.
    pub reading: &'static str,
    pub meaning: &'static str,
}

/// Which turn it is: it changes every so many minutes, and at midnight if that is once a day.
pub fn turn(local: i64, every: i64) -> i64 {
    local.div_euclid(every.max(1) * 60)
}
pub fn phrase(code: &str, turn: i64) -> Option<Phrase> {
    let all = languages();
    let at = all.iter().position(|c| *c == code)?;
    let own = if polish() { "pl" } else { "en" };
    // Whoever learns the language of the interface is told in the other one.
    let own = if own != code {
        own
    } else if code == "en" {
        "pl"
    } else {
        "en"
    };
    let own = all.iter().position(|c| *c == own)?;
    let lines: Vec<&str> = TEXT.lines().skip(1).collect();
    // Not in the order they are written in; 11 has nothing in common with their number.
    let l: Vec<&str> = lines[(turn * 11).rem_euclid(lines.len() as i64) as usize].split('|').collect();
    let (text, reading) = l.get(at)?.split_once('{').unwrap_or((l.get(at)?, ""));
    Some(Phrase { text, reading: reading.trim_end_matches('}'), meaning: l.get(own)?.split('{').next()? })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_language_has_every_sentence() {
        let n = languages().len();
        let count = TEXT.lines().count() as i64 - 1;
        assert!(n >= 11 && count >= 40);
        for l in TEXT.lines() {
            let p: Vec<&str> = l.split('|').collect();
            assert!(p.len() == n && p.iter().all(|x| !x.trim().is_empty() && x.trim() == *x), "{l}");
        }
        for code in languages() {
            let seen: std::collections::BTreeSet<&str> = (0..count).map(|t| phrase(code, t).unwrap().text).collect();
            assert_eq!(seen.len() as i64, count, "{code}: none comes twice before all have been");
            for t in 0..count {
                let p = phrase(code, t).unwrap();
                assert_eq!(!p.reading.is_empty(), ["ja", "ko", "zh"].contains(&code), "{}", p.text);
                assert!(p.meaning != p.text && !p.text.contains(['{', '}']) && !p.reading.contains(['{', '}']));
            }
        }
        assert!(phrase("xx", 0).is_none() && phrase("", 0).is_none());
        assert!(phrase("es", -5).is_some());
    }
    #[test]
    fn it_changes_on_time() {
        let midnight = 20_000 * 86400;
        assert_eq!(turn(midnight, 1440), turn(midnight + 86399, 1440));
        assert_ne!(turn(midnight - 1, 1440), turn(midnight, 1440));
        assert_ne!(turn(midnight, 10), turn(midnight + 600, 10));
    }
}
