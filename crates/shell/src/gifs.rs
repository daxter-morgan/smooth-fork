//! Behind the island of GIFs: asks for them, puts them on the clipboard, and lets them stand on the screen.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::keep;
use crate::state::*;
use crate::views::topic;
use smooth_compose::painter::Bitmap;
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::gif::is_gif;
use smooth_core::gifs::{answer, ask, file_name, own, Floating, Gif, Kept, Source};
use smooth_core::i18n::{polish, tr};
use smooth_platform::clipboard::{self, Clip};
use smooth_platform::float::{Cmd, Event, Floats, Show};
use smooth_platform::{image, log, util, web};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FILE: &str = "gifs.dat";
/// Previews: how large a file may be, how many pixels a side, and how many frames.
const SMALL: usize = 6 << 20;
const SIDE: u32 = 180;
const FRAMES: usize = 14;
/// What is copied or shown may be so large.
const LARGE: usize = 30 << 20;
/// Between two pictures of the previews, in milliseconds.
const STEP: u64 = 70;
/// How often one that stood on the screen is asked for again after a start without a network.
const TRIES: u32 = 10;

/// Counts up with every search. Whatever belongs to an older one is dropped.
static TURN: AtomicU64 = AtomicU64::new(0);

/// What a picture is fetched for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Copy,
    Show,
    /// It stood there before Smooth was closed.
    Again(u32),
}
/// A picture that is here, ready for its purpose.
pub enum Here {
    Clip(Clip),
    Bytes(Vec<u8>),
    Failed,
}

/// From the web, or from a file of the user.
fn fetch(address: &str, limit: usize) -> Option<Vec<u8>> {
    if address.starts_with("https://") {
        return web::fetch(address, limit, |_| ()).ok();
    }
    let size = std::fs::metadata(address).ok().filter(|m| m.is_file())?.len();
    (size <= limit as u64).then(|| std::fs::read(address).ok()).flatten()
}
fn folder() -> PathBuf {
    util::data_dir().join("gifs")
}
/// Files that were copied yesterday nobody will paste any more.
fn sweep() {
    for f in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
        let old = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() > 86400));
        if old {
            let _ = std::fs::remove_file(f.path());
        }
    }
}
/// As a file a GIF keeps moving wherever it is pasted; as a picture it would stand still.
fn clip(g: &Gif, bytes: Vec<u8>) -> Option<Clip> {
    if !is_gif(&bytes) {
        return Some(Clip::Png(image::png(&image::decode(&bytes, 0).ok()?).ok()?));
    }
    sweep();
    let path = folder().join(format!("{}.gif", file_name(&g.title)));
    std::fs::create_dir_all(folder()).ok()?;
    std::fs::write(&path, bytes).ok()?;
    Some(Clip::Files(vec![path.to_string_lossy().into_owned()]))
}

impl App {
    pub fn load_gifs(&mut self) {
        let kept: Kept = keep::here().load(FILE);
        (self.st.gifs.keys, self.st.gifs.out) = (kept.keys, kept.out);
        util::thread("gifs", sweep);
        self.look_after_gifs();
    }
    /// At the start, and whenever the arrangement has changed: without the island nobody could take them away.
    pub fn look_after_gifs(&mut self) {
        if self.st.gifs.out.is_empty() {
            return;
        }
        if self.st.cfg.bar.has(Island::Gifs) {
            return self.after(Tick::GifBack, 0);
        }
        while let Some(f) = self.st.gifs.out.first() {
            self.hide_gif(f.id);
        }
    }
    /// Bring back those that stood on the screen and do not yet.
    pub fn gifs_back(&mut self) {
        let g = &mut self.st.gifs;
        let away: Vec<_> = g.out.iter().filter(|f| !g.up.contains(&f.id)).map(|f| (f.id, f.gif.clone())).collect();
        if away.is_empty() || g.tries >= TRIES || self.run.hands_off {
            return;
        }
        g.tries += 1;
        for (id, gif) in away {
            self.get_gif(gif, Aim::Again(id));
        }
        self.after(Tick::GifBack, 60_000);
    }
    fn save_gifs(&self) {
        let g = &self.st.gifs;
        log::check("saving the GIFs", keep::here().save(FILE, &Kept { keys: g.keys.clone(), out: g.out.clone() }));
    }

    // Looking for them.

    pub fn open_gifs(&mut self) {
        self.st.drafts.insert(Field::Gif, TextBox::default());
        self.set_field(Some(Field::Gif));
        self.st.gifs.asked = None;
        self.find_gifs(0);
    }
    /// The panel is gone, and with it everything it showed.
    pub fn shut_gifs(&mut self) {
        TURN.fetch_add(1, SeqCst);
        self.cancel(Tick::Gif);
        self.cancel(Tick::GifSearch);
        let g = &mut self.st.gifs;
        g.pics.clear();
        g.found.clear();
        (g.busy, g.more, g.page, g.error, g.asked, g.getting) = (false, false, 0, None, None, None);
    }
    /// After a pause in typing. One letter is not worth a question.
    pub fn gif_typed(&mut self) {
        let n = self.st.draft(Field::Gif).trim().chars().count();
        if n != 1 {
            self.find_gifs(0);
        }
    }
    pub fn find_gifs(&mut self, page: u32) {
        let words = self.st.draft(Field::Gif).trim().to_string();
        let (source, kind) = (self.st.cfg.gifs.source, self.st.cfg.gifs.kind());
        let g = &mut self.st.gifs;
        let question = format!("{source:?} {kind:?} {page} {words}");
        // Enter after the pause has asked already; after a failure it asks again.
        if g.asked.as_ref() == Some(&question) && g.error.is_none() {
            return;
        }
        let turn = TURN.fetch_add(1, SeqCst) + 1;
        g.pics.clear();
        g.found.clear();
        (g.turn, g.page, g.more, g.busy, g.error, g.asked) = (turn, page, false, false, None, Some(question));
        self.dirty |= topic::GIFS;
        if let Some(one) = own(&words) {
            return self.gifs_found(turn, Ok((vec![one], false)));
        }
        if !g.keys.open(source) || words.is_empty() && !source.trends() {
            return;
        }
        g.busy = true;
        let url = ask(source, kind, g.keys.of(source), &words, page, polish());
        let link = self.link.clone();
        util::thread("gifs", move || {
            let look = || match web::ask(&url, &[], None) {
                Ok((200, s)) => answer(source, &s),
                Ok((429, _)) => Err(tr("Too many searches for now, try again later").into()),
                Ok((_, s)) => answer(source, &s).and(Err(String::new())),
                Err(_) => Err(String::new()),
            };
            let mut found = look();
            // Wikimedia is often too busy for a moment. The others count every question.
            for _ in 0..2 {
                if found.is_ok() || source != Source::Commons || TURN.load(SeqCst) != turn {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1500));
                found = look();
            }
            if TURN.load(SeqCst) == turn {
                link.send(Msg::GifsFound(turn, found));
            }
        });
    }
    pub fn gifs_found(&mut self, turn: u64, found: Result<(Vec<Gif>, bool), String>) {
        let g = &mut self.st.gifs;
        if g.turn != turn {
            return;
        }
        g.busy = false;
        self.dirty |= topic::GIFS;
        match found {
            Err(e) => g.error = Some(e),
            Ok((found, more)) => {
                (g.found, g.more, g.began) = (found, more, Some(Instant::now()));
                let list: Vec<String> = g.found.iter().map(|x| x.small.clone()).rev().collect();
                let list = Arc::new(Mutex::new(list));
                for _ in 0..4 {
                    let (list, link) = (list.clone(), self.link.clone());
                    util::thread("previews", move || loop {
                        let next = list.lock().unwrap().pop();
                        let Some(url) = next.filter(|_| TURN.load(SeqCst) == turn) else { return };
                        let film = fetch(&url, SMALL).and_then(|b| image::film(b, SIDE, FRAMES).ok()).unwrap_or_default();
                        link.send(Msg::GifPic(turn, url, film));
                    });
                }
            }
        }
    }
    pub fn gif_pic(&mut self, turn: u64, url: String, film: Vec<(image::Pixels, u32)>) {
        if self.st.gifs.turn != turn || TURN.load(SeqCst) != turn {
            return;
        }
        let moves = film.len() > 1 && !self.motion.reduced;
        // One that does not move needs no more than its first picture.
        let most = if moves { FRAMES } else { 1 };
        self.st.gifs.pics.insert(url, film.into_iter().take(most).map(|(p, ms)| (Bitmap::new(p.w, p.h, p.bgra), ms)).collect());
        self.dirty |= topic::GIFS;
        if moves {
            self.after(Tick::Gif, STEP);
        }
    }
    /// The next moment of what moves in the panel.
    pub fn gif_tick(&mut self) {
        if self.panel() == Some(&What::Widget(Island::Gifs)) {
            self.dirty |= topic::GIFS;
            self.after(Tick::Gif, STEP);
        }
    }

    // What is done with them.

    pub fn gif(&mut self, what: GifDo) {
        match what {
            GifDo::Source(s) => {
                self.set(|c| c.gifs.source = s);
                self.find_gifs(0);
            }
            GifDo::Kind(k) => {
                self.set(|c| c.gifs.kind = k);
                self.find_gifs(0);
            }
            GifDo::Page(on) => {
                let p = self.st.gifs.page;
                self.find_gifs(if on { p + 1 } else { p.saturating_sub(1) });
            }
            GifDo::Copy(i) | GifDo::Show(i) => {
                // One at a time.
                if self.st.gifs.getting.is_none() {
                    if let Some(g) = self.st.gifs.found.get(i).cloned() {
                        self.st.gifs.getting = Some(i);
                        self.get_gif(g, if what == GifDo::Copy(i) { Aim::Copy } else { Aim::Show });
                    }
                }
            }
            GifDo::Link(i) => {
                if let Some(l) = self.st.gifs.found.get(i).map(|g| g.link.clone()) {
                    if self.copy(&l) {
                        self.close(true);
                        self.say(tr("Copied"), &l);
                    }
                }
            }
            GifDo::Move(id) => {
                let loose = !self.st.gifs.moving.remove(&id);
                if loose {
                    self.st.gifs.moving.insert(id);
                }
                self.float(Cmd::Loose(id, loose));
            }
            GifDo::Fade(id) => {
                if let Some(f) = self.st.gifs.out.iter_mut().find(|f| f.id == id) {
                    f.fade = if f.fade <= 25 { 100 } else { f.fade - 25 };
                    let fade = f.fade;
                    self.float(Cmd::Fade(id, fade));
                    self.save_gifs();
                }
            }
            GifDo::Hide(id) => self.hide_gif(id),
        }
        self.dirty |= topic::GIFS | topic::VIEW;
    }
    fn get_gif(&self, g: Gif, aim: Aim) {
        // Automatic checks leave the clipboard and the screen alone.
        if self.run.hands_off {
            return;
        }
        let link = self.link.clone();
        util::thread("gifs", move || {
            let here = fetch(&g.full, LARGE).and_then(|b| match aim {
                Aim::Copy => clip(&g, b).map(Here::Clip),
                _ => Some(Here::Bytes(b)),
            });
            link.send(Msg::GifHere(g, aim, here.unwrap_or(Here::Failed)));
        });
    }
    pub fn gif_here(&mut self, g: Gif, aim: Aim, here: Here) {
        if aim == Aim::Copy || aim == Aim::Show {
            self.st.gifs.getting = None;
            self.dirty |= topic::GIFS;
        }
        match (here, aim) {
            (Here::Clip(c), _) => {
                if clipboard::write(self.link_host(), &c) {
                    self.gifs_done();
                    self.say(tr("Copied"), &g.title);
                } else {
                    self.sorry(tr("That did not work"), &g.title);
                }
            }
            (Here::Bytes(bytes), Aim::Again(id)) => {
                if let Some(f) = self.st.gifs.out.iter().find(|f| f.id == id).cloned() {
                    self.put_gif(&f, bytes, false);
                }
            }
            (Here::Bytes(bytes), _) => {
                let id = self.st.gifs.out.iter().map(|f| f.id).max().unwrap_or(0) + 1;
                let here = self.here();
                let Some((x, y, wide, high, scale)) = self.screen(here).map(|s| (s.m.x, s.m.y, s.m.w, s.m.h, s.m.scale)) else { return };
                let w = (240.0 * scale) as i32;
                let f = Floating { id, gif: g, x: x + (wide - w) / 2, y: y + high / 3, w, fade: 100 };
                self.st.gifs.moving.insert(id);
                self.put_gif(&f, bytes, true);
                self.st.gifs.out.push(f);
                self.save_gifs();
                self.gifs_done();
                self.dirty |= topic::VIEW;
                self.say(tr("Drag it where you want it"), tr("The wheel changes its size, a double click fixes it"));
            }
            // It may be the network, which is asked again.
            (Here::Failed, Aim::Again(_)) => {}
            (Here::Failed, _) => self.sorry(tr("That did not work"), tr("The picture could not be fetched")),
        }
    }
    /// The panel has done its duty, unless something else was opened in the meantime.
    fn gifs_done(&mut self) {
        if self.panel() == Some(&What::Widget(Island::Gifs)) {
            self.close(true);
        }
    }

    // On the screen.

    fn put_gif(&mut self, f: &Floating, bytes: Vec<u8>, loose: bool) {
        self.st.gifs.up.insert(f.id);
        self.float(Cmd::Put(Show { id: f.id, bytes, x: f.x, y: f.y, w: f.w, fade: f.fade, loose }));
    }
    fn float(&mut self, c: Cmd) {
        let link = &self.link;
        self.floats.get_or_insert_with(|| Floats::start(link.post(Msg::Float))).send(c);
    }
    fn hide_gif(&mut self, id: u32) {
        let g = &mut self.st.gifs;
        g.out.retain(|f| f.id != id);
        g.moving.remove(&id);
        if g.up.remove(&id) {
            self.float(Cmd::Remove(id));
        }
        self.save_gifs();
        self.dirty |= topic::GIFS | topic::VIEW;
    }
    pub fn floated(&mut self, e: Event) {
        match e {
            Event::Placed(id, x, y, w) => {
                if let Some(f) = self.st.gifs.out.iter_mut().find(|f| f.id == id) {
                    (f.x, f.y, f.w) = (x, y, w);
                    self.save_gifs();
                }
            }
            Event::Fixed(id) => _ = self.st.gifs.moving.remove(&id),
            Event::Failed(id) => {
                self.hide_gif(id);
                self.sorry(tr("That did not work"), tr("This picture cannot be shown"));
            }
        }
        self.dirty |= topic::GIFS;
    }
    /// A key from the settings. Who has just entered one wants to use it.
    pub fn gif_key(&mut self, s: Source, key: String) {
        if self.st.gifs.keys.of(s) == key {
            return;
        }
        if !key.is_empty() {
            self.set(|c| c.gifs.source = s);
        }
        self.st.gifs.keys.set(s, key);
        self.save_gifs();
        self.dirty |= topic::VIEW;
    }
}

/// What the panel shows of a preview at this moment.
pub fn frame(film: &[(std::rc::Rc<Bitmap>, u32)], since: Duration) -> Option<&Bitmap> {
    let all: u32 = film.iter().map(|f| f.1).sum();
    let mut at = since.as_millis() as u64 % u64::from(all.max(1));
    for (b, ms) in film {
        if at < u64::from(*ms) {
            return Some(b);
        }
        at -= u64::from(*ms);
    }
    film.first().map(|f| &*f.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_go_round() {
        let film: Vec<_> = [100, 50].iter().enumerate().map(|(i, ms)| (Bitmap::new(1 + i as u32, 1, vec![0; 4 + 4 * i]), *ms)).collect();
        let at = |ms| frame(&film, Duration::from_millis(ms)).map(|b| b.w);
        assert_eq!([at(0), at(99), at(100), at(149), at(150)], [Some(1), Some(1), Some(2), Some(2), Some(1)]);
        assert!(frame(&[], Duration::ZERO).is_none());
    }
}
