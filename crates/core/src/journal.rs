//! A day of the journal: what was written, and what was said. It is a plain Markdown file that any program
//! can open, and may change.
use crate::date::Date;
use crate::i18n::{long_date, tr};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Voice {
    /// Name of the recording, next to the entry.
    pub file: String,
    /// What is said in it.
    pub text: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// As it is in the file; empty for a new one.
    pub title: String,
    pub text: String,
    pub voices: Vec<Voice>,
}

pub fn title(day: Date) -> String {
    format!("{} {}", long_date(day), day.y)
}
pub fn path(dir: &Path, day: Date) -> PathBuf {
    dir.join(format!("{}.md", day.key()))
}
/// `2026-12-26_143208.wav`
pub fn recording(local: i64) -> String {
    crate::date::stamp(local).replace(' ', "_") + ".wav"
}
/// The day of a recording and its minute. Any other name is not one of ours, and never leads out of the folder.
pub fn recorded(file: &str) -> Option<(Date, i64)> {
    let (day, time) = file.strip_suffix(".wav")?.split_once('_')?;
    let d = Date::parse(day).filter(|d| d.key() == day)?;
    let n: i64 = time.parse().ok().filter(|_| time.len() == 6 && time.bytes().all(|b| b.is_ascii_digit()))?;
    (n / 10000 < 24 && n / 100 % 100 < 60).then_some((d, n / 10000 * 60 + n / 100 % 100))
}

impl Entry {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.voices.is_empty()
    }
    pub fn parse(s: &str) -> Self {
        let s = s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (title, rest) = match s.split_once('\n').unwrap_or((&s, "")) {
            (t, rest) if t.starts_with("# ") => (t[2..].trim().to_string(), rest),
            _ => (String::new(), s.as_str()),
        };
        let mut e = Entry { title, ..Default::default() };
        let mut part = vec![];
        let end = |e: &mut Entry, part: &mut Vec<&str>| {
            let t = part.join("\n").trim_matches('\n').to_string();
            part.clear();
            match e.voices.last_mut() {
                Some(v) => v.text = t,
                None => e.text = t,
            }
        };
        for l in rest.split('\n') {
            // `## [Voice note 14:32](2026-12-26_143208.wav)`
            let file = l.trim_end().strip_prefix("## [").and_then(|x| x.strip_suffix(')')).and_then(|x| x.rsplit_once("](")).map(|x| x.1);
            match file.filter(|f| recorded(f).is_some()) {
                Some(f) => {
                    end(&mut e, &mut part);
                    e.voices.push(Voice { file: f.into(), text: String::new() });
                }
                None => part.push(l),
            }
        }
        end(&mut e, &mut part);
        e
    }
    pub fn write(&self, day: Date) -> String {
        let mut s = format!("# {}\n", if self.title.is_empty() { title(day) } else { self.title.clone() });
        let mut add = |t: &str| {
            if !t.trim().is_empty() {
                s += &format!("\n{}\n", t.trim_matches('\n'));
            }
        };
        add(&self.text);
        for v in &self.voices {
            let m = recorded(&v.file).map_or(0, |x| x.1);
            add(&format!("## [{} {:02}:{:02}]({})", tr("Voice note"), m / 60, m % 60, v.file));
            add(&v.text);
        }
        s
    }
    /// A recording that no entry mentions was made just before the program ended.
    fn adopt(&mut self, dir: &Path, day: Date, busy: Option<&str>) {
        let names = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok());
        let mut new: Vec<String> = names.filter(|n| recorded(n).is_some_and(|x| x.0 == day) && Some(n.as_str()) != busy && !self.voices.iter().any(|v| v.file == *n)).collect();
        new.sort();
        self.voices.extend(new.into_iter().map(|file| Voice { file, text: String::new() }));
    }
}

/// The entry of a day, and the file as it was then. `busy` is still being recorded.
pub fn load(dir: &Path, day: Date, busy: Option<&str>) -> Result<(Entry, Option<String>)> {
    let raw = match std::fs::read_to_string(path(dir, day)) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        // Not text, or not ours to read: it must not be written over either.
        Err(e) => return Err(e),
    };
    let mut e = Entry::parse(raw.as_deref().unwrap_or(""));
    e.adopt(dir, day, busy);
    Ok((e, raw))
}
/// Write an entry down; returns the file as it is now. If another program has changed it since it was `seen`,
/// that version is kept next to it.
pub fn save(dir: &Path, day: Date, e: &Entry, seen: Option<&str>, local: i64) -> Result<Option<String>> {
    let p = path(dir, day);
    let there = match std::fs::read_to_string(&p) {
        Ok(s) => Some(s),
        Err(x) if x.kind() == ErrorKind::NotFound => None,
        Err(x) => return Err(x),
    };
    // Looking at a day does not make a file.
    if there.is_none() && e.is_empty() {
        return Ok(None);
    }
    let new = e.write(day);
    if there.as_ref() == Some(&new) {
        return Ok(there);
    }
    if let Some(t) = there.filter(|t| Some(t.as_str()) != seen) {
        let time = crate::date::stamp(local);
        let other = dir.join(format!("{} ({}).md", day.key(), time.rsplit(' ').next().unwrap_or("")));
        if other.exists() {
            return Err(Error::from(ErrorKind::AlreadyExists));
        }
        crate::store::write_atomic(&other, t.as_bytes())?;
    }
    crate::store::write_atomic(&p, new.as_bytes())?;
    Ok(Some(new))
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAY: Date = Date { y: 2026, m: 12, d: 26 };
    struct Temp(PathBuf);
    impl Temp {
        fn new(n: &str) -> Self {
            let p = std::env::temp_dir().join(format!("smooth-journal-{n}-{}", std::process::id()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn entry() -> Entry {
        let v = |file: &str, text: &str| Voice { file: file.into(), text: text.into() };
        Entry { title: String::new(), text: "Rano: żółw.\n\n## Not a recording\nEnd".into(), voices: vec![v("2026-12-26_143208.wav", "I went\nout"), v("2026-12-26_150000.wav", "")] }
    }
    #[test]
    fn there_and_back() {
        let s = entry().write(DAY);
        assert!(s.starts_with("# Saturday, December 26 2026\n\nRano"), "{s}");
        assert!(s.contains("\n## [Voice note 14:32](2026-12-26_143208.wav)\n\nI went\nout\n"), "{s}");
        let e = Entry::parse(&s.replace('\n', "\r\n"));
        assert_eq!((&e.text, &e.voices), (&entry().text, &entry().voices));
        assert_eq!(e.write(DAY), s, "nothing changes by itself");
        assert_eq!(Entry::parse("# My own title\nx").write(DAY), "# My own title\n\nx\n");
        assert_eq!(Entry::parse("no title").text, "no title");
        assert_eq!(Entry::parse(""), Entry::default());
    }
    #[test]
    fn only_our_recordings() {
        assert_eq!(recording(DAY.at(14 * 60 + 32) + 8), "2026-12-26_143208.wav");
        assert_eq!(recorded("2026-12-26_143208.wav"), Some((DAY, 872)));
        for bad in ["../2026-12-26_143208.wav", "2026-12-26_1432081.wav", "2026-12-26x_143208.wav", "a.wav", "2026-12-26_+43208.wav", "2026-12-26_996000.wav"] {
            assert_eq!(recorded(bad), None, "{bad}");
        }
        assert!(Entry::parse("# x\n## [a](C:\\secret.wav)").voices.is_empty());
    }
    #[test]
    fn saving() {
        let t = Temp::new("save");
        assert_eq!(save(&t.0, DAY, &Entry::default(), None, 0).unwrap(), None);
        assert!(!path(&t.0, DAY).exists(), "looking makes no file");
        let mut e = entry();
        let seen = save(&t.0, DAY, &e, None, 0).unwrap();
        assert_eq!(load(&t.0, DAY, None).unwrap().1, seen);
        // Someone else writes, then we do: both stay.
        std::fs::write(path(&t.0, DAY), "# x\n\nfrom Notepad\n").unwrap();
        e.text = "ours".into();
        save(&t.0, DAY, &e, seen.as_deref(), DAY.at(61)).unwrap();
        assert_eq!(load(&t.0, DAY, None).unwrap().0.text, "ours");
        assert!(std::fs::read_to_string(t.0.join("2026-12-26 (010100).md")).unwrap().contains("Notepad"));
    }
    #[test]
    fn what_cannot_be_read_is_not_replaced() {
        let t = Temp::new("bad");
        std::fs::write(path(&t.0, DAY), [0xff, 0xfe, 0x00, 0xd8]).unwrap();
        assert!(load(&t.0, DAY, None).is_err() && save(&t.0, DAY, &entry(), None, 0).is_err());
        assert_eq!(std::fs::read(path(&t.0, DAY)).unwrap().len(), 4);
    }
    #[test]
    fn a_lost_recording_is_found() {
        let t = Temp::new("lost");
        for f in ["2026-12-26_090000.wav", "2026-12-26_100000.wav", "2026-12-25_100000.wav", "song.wav"] {
            std::fs::write(t.0.join(f), "x").unwrap();
        }
        let e = load(&t.0, DAY, Some("2026-12-26_100000.wav")).unwrap().0;
        assert_eq!(e.voices.iter().map(|v| v.file.as_str()).collect::<Vec<_>>(), ["2026-12-26_090000.wav"]);
    }
}
