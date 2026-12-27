//! Finds the bookmarks of the browsers on this PC. It only reads, and nothing is copied anywhere.
use crate::sqlite::Db;
use smooth_core::bookmarks::{chromium, count, firefox, profiles, Source};
use std::path::{Path, PathBuf};

/// Where browsers made from Chromium keep their profiles.
const LOCAL: [(&str, &str); 6] = [
    ("Brave", r"BraveSoftware\Brave-Browser\User Data"),
    ("Chrome", r"Google\Chrome\User Data"),
    ("Edge", r"Microsoft\Edge\User Data"),
    ("Vivaldi", r"Vivaldi\User Data"),
    ("Chromium", r"Chromium\User Data"),
    ("Arc", r"Packages\TheBrowserCompany.Arc_ttt1ap7aakyb4\LocalCache\Local\Arc\User Data"),
];
const ROAMING: [(&str, &str); 2] = [("Opera", r"Opera Software\Opera Stable"), ("Opera GX", r"Opera Software\Opera GX Stable")];
/// And those made from Firefox.
const FOXES: [(&str, &str); 4] = [("Firefox", r"Mozilla\Firefox\Profiles"), ("LibreWolf", r"librewolf\Profiles"), ("Waterfox", r"Waterfox\Profiles"), ("Zen", r"zen\Profiles")];
const STORE_FOX: &str = r"Packages\Mozilla.Firefox_n80bbvh6b1yt2\LocalCache\Roaming\Mozilla\Firefox\Profiles";
/// Bookmarks of a person take a hundredth of this.
const LIMIT: u64 = 64 << 20;

pub fn all() -> Vec<Source> {
    let dir = |v: &str| std::env::var_os(v).map(PathBuf::from).unwrap_or_default();
    let (local, roaming) = (dir("LOCALAPPDATA"), dir("APPDATA"));
    let mut out = vec![];
    for (name, d) in LOCAL {
        out.extend(from_chromium(name, &local.join(d)));
    }
    for (name, d) in ROAMING {
        out.extend(from_chromium(name, &roaming.join(d)));
    }
    for (name, d) in FOXES {
        out.extend(from_firefox(name, &roaming.join(d)));
    }
    out.extend(from_firefox("Firefox", &local.join(STORE_FOX)));
    out
}
fn read(p: &Path) -> Option<String> {
    std::fs::metadata(p).ok().filter(|m| m.is_file() && m.len() < LIMIT)?;
    std::fs::read(p).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}
fn folders(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}
fn last(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
/// Those without any are left out, and one that is alone needs no name.
fn tidy(mut v: Vec<Source>) -> Vec<Source> {
    v.retain(|s| count(&s.marks) > 0);
    if let [one] = &mut v[..] {
        one.profile.clear();
    }
    v
}
fn from_chromium(browser: &str, dir: &Path) -> Vec<Source> {
    let names = read(&dir.join("Local State")).map(|s| profiles(&s)).unwrap_or_default();
    // Older versions of Opera have a single profile, right there.
    let all = std::iter::once(dir.to_path_buf()).chain(folders(dir));
    let one = |p: PathBuf| {
        // Those of the account are kept apart from those of this PC.
        let marks = ["Bookmarks", "AccountBookmarks"].iter().filter_map(|f| chromium(&read(&p.join(f))?)).flatten().collect();
        let key = last(&p);
        Source { browser: browser.into(), profile: names.get(&key).cloned().unwrap_or(key), marks }
    };
    tidy(all.map(one).collect())
}
fn from_firefox(browser: &str, dir: &Path) -> Vec<Source> {
    let one = |p: PathBuf| {
        let name = last(&p);
        // `x1y2z3.default-release`
        let profile = name.split_once('.').map_or(name.as_str(), |n| n.1).to_string();
        Some(Source { browser: browser.into(), profile, marks: firefox(&places(&p.join("places.sqlite"))?) })
    };
    tidy(folders(dir).into_iter().filter_map(one).collect())
}
/// Firefox keeps its database to itself while it runs. It is read as it lies on the disk: what was added in
/// the last minutes may be missing, but nothing is waited for, and nothing is left behind.
fn places(p: &Path) -> Option<Vec<Vec<String>>> {
    if !p.is_file() {
        return None;
    }
    let sql = c"SELECT b.id, b.parent, b.type, b.title, p.url, b.guid FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id = b.fk ORDER BY b.parent, b.position";
    Db::still(p)?.rows(sql, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::bookmarks::Mark;
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn temp(name: &str) -> Temp {
        let d = std::env::temp_dir().join(format!("smooth marks #1 100% {name} {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Temp(d)
    }

    #[test]
    fn firefox_while_it_runs() {
        let t = temp("fox");
        let d = t.0.join("abc.default-release");
        std::fs::create_dir_all(&d).unwrap();
        let db = Db::make(&d.join("places.sqlite")).unwrap();
        for sql in [
            c"PRAGMA locking_mode=EXCLUSIVE",
            c"PRAGMA journal_mode=WAL",
            c"CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT)",
            c"CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, position INTEGER, title TEXT, guid TEXT)",
            c"INSERT INTO moz_places VALUES (1, 'https://a.example/'), (2, 'https://b.example/')",
            c"INSERT INTO moz_bookmarks VALUES (3, 2, NULL, 1, 1, 'toolbar', 'toolbar_____'), (4, 1, 2, 3, 1, 'Second', 'x'), (5, 1, 1, 3, 0, 'First', 'y')",
            c"PRAGMA wal_checkpoint(TRUNCATE)",
        ] {
            db.rows(sql, 0).unwrap();
        }
        // It is still open, and locked, as it is in Firefox.
        let v = from_firefox("Firefox", &t.0);
        let l = |name: &str, url: &str| Mark::Link { name: name.into(), url: url.into() };
        assert_eq!(v, [Source { browser: "Firefox".into(), profile: String::new(), marks: vec![l("First", "https://a.example/"), l("Second", "https://b.example/")] }]);
        drop(db);
    }
    #[test]
    fn profiles_have_names() {
        let t = temp("chrome");
        let file = |url: &str| format!(r#"{{"roots":{{"bookmark_bar":{{"children":[{{"name":"A","url":"{url}"}}]}}}}}}"#);
        for (d, f, url) in [
            ("Default", "Bookmarks", "https://a.example/"),
            ("Default", "AccountBookmarks", "https://b.example/"),
            ("Profile 1", "AccountBookmarks", "https://c.example/"),
            ("Guest Profile", "Bookmarks", "chrome://x"),
        ] {
            std::fs::create_dir_all(t.0.join(d)).unwrap();
            std::fs::write(t.0.join(d).join(f), file(url)).unwrap();
        }
        std::fs::write(t.0.join("Local State"), r#"{"profile":{"info_cache":{"Default":{"name":"Ada"}}}}"#).unwrap();
        let v = from_chromium("Chrome", &t.0);
        assert_eq!(v.iter().map(|s| (s.name(), count(&s.marks))).collect::<Vec<_>>(), [("Chrome · Ada".into(), 2), ("Chrome · Profile 1".into(), 1)]);
        assert!(from_chromium("Chrome", &t.0.join("nowhere")).is_empty());
    }
}
