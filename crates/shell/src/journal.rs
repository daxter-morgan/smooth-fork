//! The journal: opening a day, saving it while it is written, and voice notes. The files belong to the user
//! and stay when Smooth goes.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::Deck;
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::journal::{self, Entry, Voice};
use smooth_core::{ink, psyche};
use smooth_platform::{files, log, util, voice, whisper};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What is being recorded. It goes to the day it began on, whatever is on the screen by then.
pub struct Tape {
    stop: Arc<AtomicBool>,
    dir: PathBuf,
    file: String,
}
/// What came of a voice note.
pub struct Said {
    pub dir: PathBuf,
    pub file: String,
    pub text: Result<String, String>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").filter(|_| std::env::var_os("SMOOTH_HOME").is_none()).map(PathBuf::from)
}
pub fn usual() -> PathBuf {
    home().map_or_else(|| util::data_dir().join("journal"), |h| util::documents().unwrap_or(h).join("Smooth Journal"))
}
/// Whether what is written there goes to OneDrive too.
pub fn in_cloud(dir: &Path) -> bool {
    dir.components().any(|c| c.as_os_str().to_string_lossy().starts_with("OneDrive"))
}
/// Bring entries of older versions to where they are looked for now: a folder for each day, in Documents.
fn move_in(st: &State) {
    let dir = folder(st);
    // It used to be next to Documents.
    let old = home().map(|h| h.join("Smooth Journal")).filter(|o| st.cfg.journal.folder.is_empty() && *o != dir);
    for from in old.iter().chain([&dir]) {
        let (moved, left) = journal::gather(from, &dir, *from == dir);
        if moved + left > 0 {
            log::info(format!("files of the journal moved into the folders of their days: {moved}, left where they were: {left}"));
        }
    }
    // Only if it is empty.
    if let Some(o) = old {
        let _ = std::fs::remove_dir(o);
    }
}
pub fn folder(st: &State) -> PathBuf {
    match st.cfg.journal.folder.as_str() {
        "" => usual(),
        f => f.into(),
    }
}
/// The cards that come with Smooth. See `assets/tarot`.
pub static CARDS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/tarot.rs"));
/// See `assets/saints`.
pub static SAINTS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/saints.rs"));
fn ours(st: &State) -> &'static [(&'static str, &'static [u8])] {
    match st.cfg.general.cards {
        Deck::Tarot => CARDS,
        Deck::Saints => SAINTS,
        Deck::None => &[],
    }
}
/// Where the user's own cards are looked for, unless the settings say otherwise.
pub fn usual_deck(st: &State) -> PathBuf {
    let (short, long) = if st.cfg.general.cards == Deck::Saints { ("saints", "Smooth Saints") } else { ("tarot", "Smooth Tarot") };
    home().map_or_else(|| util::data_dir().join(short), |h| h.join(long))
}
fn deck(st: &State) -> PathBuf {
    match st.cfg.deck().as_str() {
        "" => usual_deck(st),
        f => f.into(),
    }
}
fn cards(dir: &std::path::Path) -> Vec<String> {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut v: Vec<String> = all.filter_map(|f| f.file_name().into_string().ok()).filter(|n| psyche::is_card(n)).take(1000).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}
/// The card of the day that is open: from the user's folder if it has any, or else from the deck of Smooth.
pub fn card(st: &State) -> Option<Card> {
    card_of(st, st.journal.day)
}
pub fn card_of(st: &State, day: Date) -> Option<Card> {
    if !st.cfg.journal.tarot || st.cfg.general.cards == Deck::None {
        return None;
    }
    let dir = deck(st);
    let own = cards(&dir);
    let (key, file) = match psyche::draw(day, own.len()) {
        Some(i) => (format!("{}{}", crate::icons::CARD, dir.join(&own[i]).display()), own[i].as_str()),
        None => {
            let file = ours(st)[psyche::draw(day, ours(st).len())?].0;
            (format!("{}{file}", crate::icons::DECK), file)
        }
    };
    Some(Card { key, name: psyche::card_name(file) })
}
/// So many different cards, from the deck the card of the day comes from, and which order of them it is.
pub fn pull(st: &State, k: usize, seed: u64) -> (Vec<Card>, u64, u64) {
    let (dir, ours) = (deck(st), ours(st));
    let own = if ours.is_empty() { vec![] } else { cards(&dir) };
    let p = ink::pull(seed, if own.is_empty() { ours.len() } else { own.len() }, k);
    let card = |i: &usize| match own.get(*i) {
        Some(f) => Card { key: format!("{}{}", crate::icons::CARD, dir.join(f).display()), name: psyche::card_name(f) },
        None => Card { key: format!("{}{}", crate::icons::DECK, ours[*i].0), name: psyche::card_name(ours[*i].0) },
    };
    (p.cards.iter().map(card).collect(), p.number, p.of)
}
/// Show the user a folder with cards to replace. The first time it gets those of Smooth.
fn open_deck(dir: PathBuf, ours: &'static [(&str, &[u8])]) {
    util::thread("deck", move || {
        let _ = std::fs::create_dir_all(&dir);
        if cards(&dir).is_empty() {
            for (name, bytes) in ours {
                if let Err(e) = std::fs::write(dir.join(name), bytes) {
                    log::error(format!("a card cannot be saved: {:?}", e.kind()));
                    break;
                }
            }
        }
        util::open(&dir.to_string_lossy());
    });
}
/// When a day begins here, in seconds of UTC.
pub fn midnight(d: Date) -> i64 {
    let l = d.at(0);
    l - (util::to_local(l) - l)
}

impl App {
    /// The bar tells the card of today, whichever day is open.
    pub fn daily_card(&mut self) {
        let day = self.st.today();
        self.st.journal.daily = card_of(&self.st, day);
        self.st.journal.daily_on = Some(day);
        // Its picture is asked for now, so that it is there when the panel opens.
        if let Some(c) = &self.st.journal.daily {
            let _ = self.st.icon(&c.key);
        }
        self.dirty |= topic::JOURNAL;
    }
    /// Show a day. What was written on the one before is saved first, or nothing happens.
    pub fn open_journal(&mut self, day: Date) {
        if !self.save_journal() {
            return;
        }
        // What is being recorded is held by the recorder.
        if self.tape.is_none() {
            move_in(&self.st);
        }
        let busy = self.tape.as_ref().map(|t| t.file.clone());
        let j = &mut self.st.journal;
        (j.day, j.error, j.shut) = (day, None, false);
        self.st.journal.card = card(&self.st);
        self.look_for_whisper();
        match journal::load(&folder(&self.st), day, busy.as_deref()) {
            Ok((e, seen)) => (self.st.journal.entry, self.st.journal.seen) = (e, seen),
            Err(e) => {
                log::error(format!("a day of the journal cannot be read: {:?}", e.kind()));
                let j = &mut self.st.journal;
                (j.entry, j.seen, j.shut) = (Entry::default(), None, true);
                j.error = Some(tr("This day cannot be opened. Its file is left as it is.").into());
            }
        }
        self.undo.clear();
        self.journal_drafts();
        self.dirty |= topic::JOURNAL | topic::EDIT;
    }
    /// Put the entry into the text fields.
    fn journal_drafts(&mut self) {
        let st = &mut self.st;
        st.drafts.retain(|f, _| !matches!(f, Field::Voice(_)));
        st.drafts.insert(Field::Journal, TextBox::new(&st.journal.entry.text));
        for (i, v) in st.journal.entry.voices.iter().enumerate() {
            st.drafts.insert(Field::Voice(i), TextBox::new(&v.text));
        }
    }
    pub fn journal_edited(&mut self, f: Field) {
        let t = self.st.draft(f).to_string();
        let e = &mut self.st.journal.entry;
        match f {
            Field::Voice(i) => match e.voices.get_mut(i) {
                Some(v) => v.text = t,
                None => return,
            },
            _ => e.text = t,
        }
        self.journal_changed();
    }
    fn journal_changed(&mut self) {
        self.st.journal.unsaved = true;
        self.after(Tick::Save, 800);
        self.dirty |= topic::JOURNAL;
    }
    /// `false` if something is still only in memory.
    pub fn save_journal(&mut self) -> bool {
        let dir = folder(&self.st);
        let now = util::local_now();
        let j = &mut self.st.journal;
        if !j.unsaved {
            return true;
        }
        self.dirty |= topic::JOURNAL;
        match journal::save(&dir, j.day, &j.entry, j.seen.as_deref(), now) {
            Ok(seen) => {
                (j.seen, j.unsaved, j.error) = (seen, false, None);
                true
            }
            Err(e) => {
                log::error(format!("the journal cannot be saved: {:?}", e.kind()));
                j.error = Some(tr("Not saved: the folder cannot be written to").into());
                false
            }
        }
    }

    pub fn journal(&mut self, what: Diary) {
        let day = self.st.journal.day;
        match what {
            Diary::Day(d) => {
                if d <= self.st.today() {
                    self.open_journal(d);
                    self.set_field((!self.st.journal.shut).then_some(Field::Journal));
                }
            }
            Diary::Record => match self.tape.is_some() {
                true => self.stop_tape(),
                false => self.start_tape(),
            },
            Diary::Folder => {
                let dir = folder(&self.st);
                let _ = std::fs::create_dir_all(&dir);
                util::open(&dir.to_string_lossy());
            }
            Diary::Deck => open_deck(deck(&self.st), ours(&self.st)),
            Diary::Whisper(true) => self.fetch_whisper(),
            Diary::Whisper(false) => {
                let post = self.link.post(Msg::Whisper);
                util::thread("whisper", move || {
                    whisper::remove();
                    post(Ear::Missing);
                });
            }
            Diary::Play(i) => {
                let Some(file) = self.st.journal.entry.voices.get(i).map(|v| v.file.clone()) else { return };
                let on = self.st.journal.playing.take().is_some_and(|p| p.0 == file);
                voice::play(None);
                let path = journal::recording_path(&folder(&self.st), &file);
                if !on && voice::play(Some(&path)) {
                    let long = Duration::from_secs(voice::length(&path) as u64 + 1);
                    self.st.journal.playing = Some((file, Instant::now() + long));
                    self.later(Tick::Voice, long.as_millis() as u64 + 50);
                }
                self.dirty |= topic::JOURNAL;
            }
            Diary::Write(i) => {
                if let Some(v) = self.st.journal.entry.voices.get(i) {
                    self.write_down(folder(&self.st), v.file.clone());
                }
            }
            Diary::Delete(i) => {
                let Some(file) = self.st.journal.entry.voices.get(i).map(|v| v.file.clone()) else { return };
                if self.st.journal.busy.contains(&file) {
                    return;
                }
                // Windows cannot move what is playing.
                voice::play(None);
                self.st.journal.playing = None;
                let path = journal::recording_path(&folder(&self.st), &file);
                if path.exists() && !files::recycle(&path) {
                    self.st.journal.error = Some(tr("The recording cannot be deleted").into());
                } else {
                    self.set_field(None);
                    self.st.journal.entry.voices.remove(i);
                    self.undo.clear();
                    self.journal_drafts();
                    self.journal_changed();
                }
                self.dirty |= topic::JOURNAL | topic::EDIT;
            }
        }
        debug_assert!(matches!(what, Diary::Day(_)) || day == self.st.journal.day);
    }
    /// The recording that was played is over.
    pub fn played(&mut self) {
        if self.st.journal.playing.as_ref().is_some_and(|p| p.1 <= Instant::now()) {
            self.st.journal.playing = None;
            self.dirty |= topic::JOURNAL;
        }
    }

    fn start_tape(&mut self) {
        // It would be on the recording.
        voice::play(None);
        self.st.journal.playing = None;
        let dir = folder(&self.st);
        let file = journal::recording(util::local_now());
        let stop = Arc::new(AtomicBool::new(false));
        self.tape = Some(Tape { stop: stop.clone(), dir: dir.clone(), file: file.clone() });
        self.st.journal.recording = Some((Instant::now(), 0.0));
        self.st.journal.error = None;
        let (level, done) = (self.link.post(Msg::Loudness), self.link.post(Msg::Recorded));
        util::thread("voice note", move || {
            let path = journal::recording_path(&dir, &file);
            let end = std::fs::create_dir_all(path.parent().unwrap_or(&dir)).and_then(|_| voice::record(&path, &stop, |v| level(v)));
            done(end.map_err(|e| e.to_string()));
        });
        self.dirty |= topic::JOURNAL;
    }
    pub fn stop_tape(&mut self) {
        if let Some(t) = &self.tape {
            t.stop.store(true, Relaxed);
        }
    }
    pub fn loudness(&mut self, v: f32) {
        if let Some(r) = &mut self.st.journal.recording {
            r.1 = v;
            self.dirty |= topic::JOURNAL;
        }
    }
    pub fn recorded(&mut self, end: Result<(), String>) {
        self.st.journal.recording = None;
        self.dirty |= topic::JOURNAL;
        let Some(t) = self.tape.take() else { return };
        let path = journal::recording_path(&t.dir, &t.file);
        if let Err(e) = end {
            log::error(format!("a voice note was not recorded: {e}"));
            // Only an empty one of our own is thrown away.
            if path.exists() && voice::length(&path) == 0 {
                let _ = std::fs::remove_file(&path);
            }
            if !path.exists() {
                self.st.journal.error = Some(tr("The microphone cannot be used. Is it blocked or unplugged?").into());
                return;
            }
        }
        self.voice(&t.dir, &t.file, |_| {});
        if self.st.cfg.journal.transcribe {
            self.write_down(t.dir, t.file);
        }
    }
    pub fn look_for_whisper(&mut self) {
        if !matches!(self.st.journal.ear, Ear::Fetching(_)) {
            whisper::tidy();
            self.st.journal.ear = if whisper::ready() { Ear::Ready } else { Ear::Missing };
        }
    }
    fn fetch_whisper(&mut self) {
        if matches!(self.st.journal.ear, Ear::Fetching(_)) {
            return;
        }
        self.whisper(Ear::Fetching(0.0));
        let post = self.link.post(Msg::Whisper);
        util::thread("whisper", move || {
            let told = std::cell::Cell::new(0.0);
            let end = whisper::install(|v| {
                if v >= told.get() + 0.01 {
                    told.set(v);
                    post(Ear::Fetching(v));
                }
            });
            post(if end.is_ok() { Ear::Ready } else { Ear::Failed });
        });
    }
    pub fn whisper(&mut self, e: Ear) {
        self.st.journal.ear = e;
        // It is shown in the settings too.
        self.dirty |= topic::JOURNAL | topic::VIEW;
    }
    fn write_down(&mut self, dir: PathBuf, file: String) {
        let j = &mut self.st.journal;
        if j.busy.contains(&file) {
            return;
        }
        j.silent.retain(|f| f.0 != file);
        j.busy.push(file.clone());
        self.dirty |= topic::JOURNAL;
        let post = self.link.post(Msg::Said);
        util::thread("transcription", move || {
            let path = journal::recording_path(&dir, &file);
            let better = whisper::ready().then(|| whisper::transcribe(&path).inspect_err(|e| log::error(format!("Whisper did not write down a voice note: {e}"))));
            let text = if let Some(Ok(t)) = better {
                Ok(t)
            } else if voice::can_transcribe() {
                voice::transcribe(&path).map_err(|e| {
                    log::error(format!("a voice note was not written down: {e}"));
                    tr("Windows could not write this down").to_string()
                })
            } else {
                Err(tr("Windows has no speech recognition for your language").into())
            };
            post(Said { dir, file, text });
        });
    }
    pub fn said(&mut self, s: Said) {
        self.st.journal.busy.retain(|f| *f != s.file);
        self.dirty |= topic::JOURNAL;
        match s.text {
            Ok(t) if !t.trim().is_empty() => self.voice(&s.dir, &s.file, |v| {
                // Someone may have begun to write it down by hand.
                v.text = if v.text.trim().is_empty() { t } else { format!("{}\n{t}", v.text.trim_end()) };
            }),
            Ok(_) => self.st.journal.silent.push((s.file, tr("No words were recognised").into())),
            Err(e) => self.st.journal.silent.push((s.file, e)),
        }
    }
    /// Change a voice note where it belongs: in the day on the screen, or in the file of another.
    fn voice(&mut self, dir: &Path, file: &str, change: impl FnOnce(&mut Voice)) {
        fn find<'a>(e: &'a mut Entry, file: &str) -> &'a mut Voice {
            let i = e.voices.iter().position(|v| v.file == file).unwrap_or_else(|| {
                e.voices.push(Voice { file: file.into(), text: String::new() });
                e.voices.len() - 1
            });
            &mut e.voices[i]
        }
        let Some((day, _)) = journal::recorded(file) else { return };
        if day == self.st.journal.day && dir == folder(&self.st) && !self.st.journal.shut {
            let n = self.st.journal.entry.voices.len();
            let v = find(&mut self.st.journal.entry, file);
            change(v);
            let text = v.text.clone();
            let i = self.st.journal.entry.voices.iter().position(|v| v.file == file).unwrap_or(n);
            self.st.drafts.insert(Field::Voice(i), TextBox::new(&text));
            self.undo.retain(|u| u.0 != Field::Voice(i));
            self.dirty |= topic::EDIT;
            return self.journal_changed();
        }
        let done = journal::load(dir, day, None).and_then(|(mut e, seen)| {
            change(find(&mut e, file));
            journal::save(dir, day, &e, seen.as_deref(), util::local_now())
        });
        log::check("adding a voice note to its day", done);
    }

    /// Remember a page before it changes, so that Ctrl+Z can bring it back.
    pub fn remember(&mut self, f: Field, big: bool) {
        let t = self.st.drafts.get(&f).cloned().unwrap_or_default();
        // What is typed in one go is taken back in one go.
        if big || self.undo_at.elapsed() > Duration::from_millis(1200) || self.undo.last().is_none_or(|u| u.0 != f) {
            if self.undo.last().is_none_or(|u| u.0 != f || u.1.text != t.text) {
                self.undo.push((f, t));
            }
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
        }
        self.undo_at = Instant::now();
    }
    pub fn take_back(&mut self, f: Field) {
        if let Some(i) = self.undo.iter().rposition(|u| u.0 == f) {
            let t = self.undo.remove(i).1;
            self.st.drafts.insert(f, t);
        }
    }
}

#[cfg(test)]
mod deck_tests {
    use super::*;
    #[test]
    fn every_card_says_something() {
        assert_eq!((CARDS.len(), SAINTS.len()), (78, 50));
        for (file, _) in CARDS.iter().chain(SAINTS) {
            let name = psyche::card_name(file);
            let text = psyche::card_meaning(&name).unwrap_or_else(|| panic!("{name}"));
            assert!((20..=90).contains(&text.chars().count()), "{name}: {text}");
        }
    }
}
