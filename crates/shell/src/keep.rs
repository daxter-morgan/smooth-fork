//! What must not lie around readable: the list of what was copied with its codes and pictures, and the
//! private addresses of calendars. `platform/vault.rs` does the encryption; this knows which files there are,
//! locks what older versions left open, and hands out a readable copy when another program needs a file.
use serde::{de::DeserializeOwned, Serialize};
use smooth_core::config::Config;
use smooth_core::stash::Stash;
use smooth_core::store;
use smooth_platform::image::{self, Pixels};
use smooth_platform::{log, util, vault};
use std::io::{Error, Read, Result};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// How long a readable copy may lie there. A program it was dragged into may take a while to read it.
const OUT: Duration = Duration::from_secs(3600);
/// Whether there are any.
static ANY_OUT: AtomicBool = AtomicBool::new(false);
/// Copies are made and put away on different threads.
static BUSY: Mutex<()> = Mutex::new(());

/// The data folder.
pub struct Keep(PathBuf);
pub fn here() -> Keep {
    Keep(util::data_dir())
}

impl Keep {
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    // The list.

    /// The list, and whether some of it is still in the open and should be saved again.
    pub fn stash(&self) -> (Stash, bool) {
        let (new, old) = (self.file("stash.dat"), self.file("stash.json"));
        let mut s: Stash = self.locked(&new).unwrap_or_default();
        if !old.exists() {
            return (s, false);
        }
        let mut before: Stash = store::load(&old);
        if s.items.is_empty() {
            return (before, true);
        }
        // An older version has run in between.
        before.items.retain(|i| s.items.iter().all(|x| x.kind != i.kind));
        for i in before.items.into_iter().rev() {
            s.push(i.kind, i.at, i.picture);
            s.items[0].pinned = i.pinned;
        }
        (s, true)
    }
    fn locked<T: DeserializeOwned>(&self, path: &Path) -> Option<T> {
        for wait in [0, 50, 150, 400, 900] {
            std::thread::sleep(Duration::from_millis(wait));
            match vault::read(path) {
                Ok(b) => match serde_json::from_slice(&b) {
                    Ok(s) => return Some(s),
                    Err(_) => break,
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
                Err(_) => {}
            }
        }
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        log::error(format!("{name}.dat cannot be opened; it is kept as {name}.bad"));
        // The next save would replace it.
        let _ = std::fs::rename(path, path.with_extension("bad"));
        None
    }
    pub fn save_stash(&self, s: &Stash) -> Result<()> {
        let (new, old) = (self.file("stash.dat"), self.file("stash.json"));
        vault::write(&new, &serde_json::to_vec(s)?)?;
        // The readable one goes only when the other is known to open.
        if old.exists() {
            vault::read(&new)?;
            std::fs::remove_file(old)?;
        }
        Ok(())
    }

    // What comes round, and how one is: nobody else's business either.

    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        self.locked(&self.file(name)).unwrap_or_default()
    }
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<()> {
        vault::write(&self.file(name), &serde_json::to_vec(value)?)
    }

    // Settings.

    /// The settings, and whether an address in them is still in the open.
    pub fn config(&self) -> (Config, bool) {
        let mut c = Config::load(&self.file("config.toml"));
        let open = private(&mut c).any(|u| !vault::is_locked_text(u));
        private(&mut c).for_each(|u| *u = vault::unlock_text(u));
        // What was locked could not be looked at before.
        c.repair();
        (c, open)
    }
    /// The first settings, with the islands chosen in the installer. Whoever has settings already keeps them.
    pub fn begin_with(&self, islands: &[smooth_core::config::Island]) -> Result<bool> {
        let new = !self.file("config.toml").exists();
        if new {
            self.save_config(&smooth_core::islands::first(islands))?;
        }
        Ok(new)
    }
    pub fn save_config(&self, c: &Config) -> Result<()> {
        let mut c = c.clone();
        for u in private(&mut c) {
            *u = vault::lock_text(u).map_err(Error::other)?;
        }
        c.save(&self.file("config.toml"))
    }

    // Pictures.

    fn pictures(&self) -> PathBuf {
        self.file("stash")
    }
    fn copies(&self) -> PathBuf {
        self.file("open")
    }
    /// Where in our folder a picture is, if it is one of ours.
    fn ours(&self, path: &str) -> Option<PathBuf> {
        let rel = Path::new(path).strip_prefix(self.pictures()).ok()?;
        (rel.components().next().is_some() && rel.components().all(|c| matches!(c, Component::Normal(_)))).then(|| rel.into())
    }
    /// One of our pictures; `None` for any other file.
    pub fn pixels(&self, path: &str, max: u32) -> Option<Pixels> {
        self.ours(path)?;
        image::decode(&vault::read(Path::new(path)).ok()?, max).ok()
    }
    /// The path to give to another program: a readable copy of one of our pictures, anything else as it is.
    pub fn opened(&self, path: &str) -> String {
        let Some(rel) = self.ours(path) else { return path.into() };
        let _busy = BUSY.lock();
        let copy = self.copies().join(rel);
        ANY_OUT.store(true, Relaxed);
        // One that is there may have been drawn on.
        let made = copy.exists() || vault::read(Path::new(path)).and_then(|b| store::write_atomic(&copy, &b)).is_ok();
        if made {
            return copy.to_string_lossy().into_owned();
        }
        log::error("a picture cannot be opened for another program");
        path.into()
    }
    /// The picture is no longer in the list.
    pub fn forget(&self, path: &str) {
        if let Some(rel) = self.ours(path) {
            remove(&self.copies().join(rel), &self.copies());
        }
    }
    /// Put away the copies nobody has touched since then. What was changed in one goes back into the list.
    fn put_away(&self, before: SystemTime) {
        let _busy = BUSY.lock();
        let mut left = false;
        for f in files(&self.copies()) {
            let old = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t <= before);
            if old && self.take_back(&f) {
                remove(&f, &self.copies());
            }
            left |= f.exists();
        }
        ANY_OUT.store(left, Relaxed);
    }
    /// `false` when the copy has something in it that would be lost.
    fn take_back(&self, copy: &Path) -> bool {
        let Ok(own) = copy.strip_prefix(self.copies()).map(|r| self.pictures().join(r)) else { return false };
        if !own.exists() {
            return true;
        }
        let Ok(now) = std::fs::read(copy) else { return false };
        // Somebody may still be writing it, so it has to be a whole picture.
        vault::read(&own).is_ok_and(|b| b == now) || image::decode(&now, 0).is_ok() && vault::write(&own, &now).is_ok()
    }
    /// Lock the pictures of older versions.
    fn lock_pictures(&self) {
        let open = |f: &PathBuf| {
            let mut head = vec![];
            std::fs::File::open(f).and_then(|f| f.take(64).read_to_end(&mut head)).is_ok() && !vault::is_locked(&head)
        };
        for f in files(&self.pictures()).into_iter().filter(|f| f.extension().is_some_and(|e| e == "png")).filter(open) {
            log::check("locking a picture", std::fs::read(&f).and_then(|b| vault::write(&f, &b)));
        }
    }
}

/// Addresses that open something by themselves. The one of Ring is the same for everybody.
fn private(c: &mut Config) -> impl Iterator<Item = &mut String> {
    c.feeds.calendars.iter_mut().chain(c.services.cameras.iter_mut().map(|c| &mut c.url).filter(|u| *u != smooth_core::services::RING))
}
/// The files in a folder and in the folders right below it.
fn files(dir: &Path) -> Vec<PathBuf> {
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    list(dir).into_iter().flat_map(|p| if p.is_dir() { list(&p) } else { vec![p] }).filter(|p| p.is_file()).collect()
}
/// A file and, if nothing else is in it, its folder.
fn remove(f: &Path, root: &Path) {
    let _ = std::fs::remove_file(f);
    if let Some(d) = f.parent().filter(|d| *d != root) {
        let _ = std::fs::remove_dir(d);
    }
}

/// Once, at the start: what a crash or an older version left in the open.
pub fn begin() {
    let now = SystemTime::now();
    util::thread("lock", move || {
        here().put_away(now);
        here().lock_pictures();
    });
}
/// Every now and then. Costs nothing while there are no copies.
pub fn tidy() {
    if ANY_OUT.load(Relaxed) {
        util::thread("lock", || here().put_away(SystemTime::now() - OUT));
    }
}
/// The program ends.
pub fn end() {
    if ANY_OUT.load(Relaxed) {
        here().put_away(SystemTime::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::due::{self, Due, Every, Unit};
    use smooth_core::stash::StashKind;

    struct Temp(Keep);
    impl Temp {
        fn new(name: &str) -> Temp {
            let d = std::env::temp_dir().join(format!("smooth-keep-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Temp(Keep(d))
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0 .0);
        }
    }
    fn code(s: &str) -> StashKind {
        StashKind::Code { code: s.into(), from: "Bank".into() }
    }
    fn png(blue: u8) -> Vec<u8> {
        image::png(&Pixels { w: 2, h: 1, bgra: vec![blue, 0, 0, 255, 0, 0, 0, 255] }).unwrap()
    }
    fn com() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
    }

    #[test]
    fn the_installer_chooses_only_once() {
        use smooth_core::config::Island;
        let t = Temp::new("first");
        assert!(t.0.begin_with(&[Island::Pet]).unwrap());
        assert!(!t.0.begin_with(&[Island::Journal]).unwrap());
        let bar = t.0.config().0.bar;
        assert_eq!(bar.order, [Island::Pet, Island::Status, Island::Pill, Island::Apps]);
    }
    #[test]
    fn appointments_are_locked() {
        let t = Temp::new("dues");
        let list = vec![due::parse("Doctor in 3 weeks", smooth_core::date::Date::new(2026, 12, 24), Every::new(1, Unit::Month)).unwrap()];
        t.0.save("dues.dat", &list).unwrap();
        let raw = std::fs::read(t.0.file("dues.dat")).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"Doctor"));
        assert_eq!(t.0.load::<Vec<Due>>("dues.dat"), list);
        assert!(t.0.load::<Vec<Due>>("none.dat").is_empty());
    }
    #[test]
    fn an_open_list_is_locked_and_then_gone() {
        let t = Temp::new("list");
        let mut s = Stash::default();
        s.push(code("482913"), 1, None);
        store::save(&t.0.file("stash.json"), &s).unwrap();
        let (mut got, open) = t.0.stash();
        assert!(open && got.items == s.items);
        t.0.save_stash(&got).unwrap();
        assert!(!t.0.file("stash.json").exists());
        let raw = std::fs::read(t.0.file("stash.dat")).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"482913"));
        // An older version has run once more.
        s.push(code("111222"), 2, None);
        store::save(&t.0.file("stash.json"), &s).unwrap();
        (got, _) = t.0.stash();
        assert_eq!(got.items.iter().map(|i| i.line()).collect::<Vec<_>>(), ["111222", "482913"]);
    }
    #[test]
    fn a_damaged_list_is_kept() {
        let t = Temp::new("bad");
        std::fs::write(t.0.file("stash.dat"), "SMOOTH-LOCKED-1\nrubbish").unwrap();
        assert!(t.0.stash().0.items.is_empty() && t.0.file("stash.bad").exists());
    }
    #[test]
    fn calendars_are_locked_in_the_settings() {
        let t = Temp::new("config");
        let url = "https://calendar.example/private-abc/basic.ics";
        std::fs::write(t.0.file("config.toml"), format!("[feeds]\ncalendars = [\"{url}\"]\n")).unwrap();
        let (c, open) = t.0.config();
        assert!(open && c.feeds.calendars == [url]);
        t.0.save_config(&c).unwrap();
        assert!(!std::fs::read_to_string(t.0.file("config.toml")).unwrap().contains("private-abc"));
        assert_eq!(t.0.config(), (c, false));
    }
    #[test]
    fn pictures_go_out_and_come_back() {
        com();
        let t = Temp::new("pictures");
        let own = t.0.pictures().join("ab").join("Picture.png");
        store::write_atomic(&own, &png(9)).unwrap();
        t.0.lock_pictures();
        assert!(vault::is_locked(&std::fs::read(&own).unwrap()));
        let path = own.to_str().unwrap();
        assert_eq!(t.0.pixels(path, 0).unwrap().bgra[0], 9);
        let copy = PathBuf::from(t.0.opened(path));
        assert!(copy != own && std::fs::read(&copy).unwrap() == png(9));
        // Not old enough yet.
        t.0.put_away(SystemTime::now() - OUT);
        assert!(copy.exists());
        // Half a file is left alone, a drawing is kept.
        std::fs::write(&copy, &png(200)[..20]).unwrap();
        t.0.put_away(SystemTime::now() + OUT);
        assert!(copy.exists() && t.0.pixels(path, 0).unwrap().bgra[0] == 9);
        std::fs::write(&copy, png(200)).unwrap();
        t.0.put_away(SystemTime::now() + OUT);
        assert!(!copy.exists() && !copy.parent().unwrap().exists());
        assert!(vault::is_locked(&std::fs::read(&own).unwrap()) && t.0.pixels(path, 0).unwrap().bgra[0] == 200);
    }
    #[test]
    fn other_files_are_left_alone() {
        let t = Temp::new("others");
        let up = t.0.pictures().join("..").join("config.toml");
        for p in [r"C:\Windows\notepad.exe", "taskmgr.exe", "https://a.example/", "", up.to_str().unwrap(), t.0.pictures().to_str().unwrap()] {
            assert_eq!(t.0.opened(p), p);
        }
    }
}
