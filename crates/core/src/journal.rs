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
/// Every day has a folder of its own, `2026.12.26`, with the entry and what was said.
pub fn day_dir(dir: &Path, day: Date) -> PathBuf {
    dir.join(day.key().replace('-', "."))
}
pub fn path(dir: &Path, day: Date) -> PathBuf {
    day_dir(dir, day).join(format!("{}.md", day.key()))
}
/// Where a recording is: with the day in its name, even if it went on past midnight.
pub fn recording_path(dir: &Path, file: &str) -> PathBuf {
    recorded(file).map_or_else(|| dir.join(file), |r| day_dir(dir, r.0).join(file))
}
/// The day a file belongs to: a recording, an entry, or another version of one, `2026-12-26 (143208).md`.
fn day_of(file: &str) -> Option<Date> {
    if let Some((d, _)) = recorded(file) {
        return Some(d);
    }
    let name = file.strip_suffix(".md")?;
    let day = name.split_once(" (").filter(|x| x.1.ends_with(')')).map_or(name, |x| x.0);
    Date::parse(day).filter(|d| d.key() == day)
}
/// Entries and recordings used to lie side by side in one folder. Put those in `from` into the folders of their days in
/// `to`. Nothing is written over, and what is not ours stays. Returns how many were moved and how many could not be.
/// `shared`: other programs may keep notes there under the same names, so an entry has to begin with a title of ours.
pub fn gather(from: &Path, to: &Path, shared: bool) -> (usize, usize) {
    let (mut moved, mut left) = (0, 0);
    for f in std::fs::read_dir(from).into_iter().flatten().flatten() {
        if !f.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let Some((name, day)) = f.file_name().into_string().ok().and_then(|n| day_of(&n).map(|d| (n, d))) else { continue };
        if shared && recorded(&name).is_none() && !titled(&f.path(), day) {
            continue;
        }
        let dir = day_dir(to, day);
        let mut there = dir.join(&name);
        if there.exists() {
            // Another version of that day. Recordings have to keep their names.
            let Some(free) = name.strip_suffix(".md").and_then(|n| (2..100).map(|i| dir.join(format!("{n} ({i}).md"))).find(|p| !p.exists())) else {
                left += 1;
                continue;
            };
            there = free;
        }
        match std::fs::create_dir_all(&dir).and_then(|_| carry(&f.path(), &there)) {
            Ok(()) => moved += 1,
            Err(_) => left += 1,
        }
    }
    (moved, left)
}
/// `# Saturday, December 26 2026`, in whichever language it was.
fn titled(file: &Path, day: Date) -> bool {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let words: Vec<&str> = text.lines().next().unwrap_or("").split(' ').collect();
    words.len() == 5 && words[0] == "#" && words[1].ends_with(',') && [words[2], words[3]].contains(&day.d.to_string().as_str()) && words[4] == day.y.to_string()
}
fn carry(from: &Path, to: &Path) -> Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    // Perhaps to another disk. The first one goes only when the second is whole.
    let whole = std::fs::copy(from, to).is_ok_and(|n| from.metadata().is_ok_and(|m| m.len() == n));
    if !whole {
        let _ = std::fs::remove_file(to);
        return Err(Error::from(ErrorKind::Other));
    }
    std::fs::remove_file(from)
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
        let names = std::fs::read_dir(day_dir(dir, day)).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok());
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
        let other = day_dir(dir, day).join(format!("{} ({}).md", day.key(), time.rsplit(' ').next().unwrap_or("")));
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
        assert!(std::fs::read_to_string(t.0.join("2026.12.26").join("2026-12-26 (010100).md")).unwrap().contains("Notepad"));
    }
    #[test]
    fn what_cannot_be_read_is_not_replaced() {
        let t = Temp::new("bad");
        std::fs::create_dir_all(day_dir(&t.0, DAY)).unwrap();
        std::fs::write(path(&t.0, DAY), [0xff, 0xfe, 0x00, 0xd8]).unwrap();
        assert!(load(&t.0, DAY, None).is_err() && save(&t.0, DAY, &entry(), None, 0).is_err());
        assert_eq!(std::fs::read(path(&t.0, DAY)).unwrap().len(), 4);
    }
    #[test]
    fn old_entries_move_into_the_folders_of_their_days() {
        let (a, b) = (Temp::new("from"), Temp::new("to"));
        let ours = ["2026-12-26.md", "2026-12-26 (010100).md", "2026-12-26_143208.wav", "2026-12-25.md"];
        for f in ours.iter().chain(&["shopping.md", "2026-12-26 plans.md", "song.wav"]) {
            std::fs::write(a.0.join(f), *f).unwrap();
        }
        // That day has been written to in the new place already.
        std::fs::create_dir_all(day_dir(&b.0, DAY)).unwrap();
        std::fs::write(path(&b.0, DAY), "new").unwrap();
        assert_eq!(gather(&a.0, &b.0, false), (4, 0));
        let day = b.0.join("2026.12.26");
        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap();
        assert_eq!((read(day.join("2026-12-26.md")), read(day.join("2026-12-26 (2).md"))), ("new".into(), ours[0].into()));
        assert_eq!((read(day.join(ours[1])), read(recording_path(&b.0, ours[2]))), (ours[1].into(), ours[2].into()));
        assert_eq!(read(b.0.join("2026.12.25").join(ours[3])), ours[3]);
        assert_eq!(std::fs::read_dir(&a.0).unwrap().count(), 3, "what is not ours stays");
        assert_eq!((gather(&a.0, &b.0, false), gather(&b.0, &b.0, true), gather(&a.0.join("no"), &b.0, false)), ((0, 0), (0, 0), (0, 0)));
        // In one folder of the user's own.
        std::fs::write(a.0.join(ours[3]), Entry { text: "x".into(), ..Default::default() }.write(Date { d: 25, ..DAY })).unwrap();
        std::fs::write(a.0.join(ours[0]), "# Plans\nof another program").unwrap();
        assert_eq!(gather(&a.0, &a.0, true), (1, 0));
        assert_eq!(load(&a.0, Date { d: 25, ..DAY }, None).unwrap().0.text, "x");
        assert!(a.0.join(ours[0]).exists());
    }
    #[test]
    fn a_lost_recording_is_found() {
        let t = Temp::new("lost");
        std::fs::create_dir_all(day_dir(&t.0, DAY)).unwrap();
        for f in ["2026-12-26_090000.wav", "2026-12-26_100000.wav", "2026-12-25_100000.wav", "song.wav"] {
            std::fs::write(day_dir(&t.0, DAY).join(f), "x").unwrap();
        }
        let e = load(&t.0, DAY, Some("2026-12-26_100000.wav")).unwrap().0;
        assert_eq!(e.voices.iter().map(|v| v.file.as_str()).collect::<Vec<_>>(), ["2026-12-26_090000.wav"]);
    }
}
