//! Bookmarks of browsers, from the files they keep. Browsers made from Chromium write JSON, Firefox has a
//! database; both come out as the same tree. Only pages of the web are taken: what else can be bookmarked,
//! such as scripts and a browser's own settings, means nothing outside of it.
use crate::i18n::tr;
use crate::search::score;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Link { name: String, url: String },
    Folder { name: String, marks: Vec<Mark> },
}
/// One browser, or one of the people who use it.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub browser: String,
    /// Empty when there is only one.
    pub profile: String,
    pub marks: Vec<Mark>,
}
impl Source {
    pub fn name(&self) -> String {
        [self.browser.as_str(), &self.profile].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ")
    }
}
/// Nobody has folders in folders this deep. A damaged file may say so.
const DEEP: usize = 40;

fn is_page(url: &str) -> bool {
    let start = |p: &str| url.get(..p.len()).is_some_and(|s| s.eq_ignore_ascii_case(p));
    (start("https://") || start("http://")) && !url.contains(|c: char| c.is_control())
}
/// `https://www.example.com:80/x` is at `example.com`.
pub fn host(url: &str) -> &str {
    let h = url.split_once("://").map_or(url, |x| x.1).split(['/', '?', '#']).next().unwrap_or("");
    let h = h.rsplit('@').next().unwrap_or(h);
    h.strip_prefix("www.").unwrap_or(h)
}
fn link(name: &str, url: &str) -> Option<Mark> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(300).collect();
    is_page(url).then(|| Mark::Link { name: if name.is_empty() { host(url).into() } else { name }, url: url.into() })
}
/// A folder with nothing in it is left out.
fn folder(name: &str, marks: Vec<Mark>) -> Option<Mark> {
    let name = if name.trim().is_empty() { tr("Folder") } else { name.trim() };
    (!marks.is_empty()).then(|| Mark::Folder { name: name.into(), marks })
}
pub fn count(marks: &[Mark]) -> usize {
    marks.iter().map(|m| if let Mark::Folder { marks, .. } = m { count(marks) } else { 1 }).sum()
}

/// The files `Bookmarks` and `AccountBookmarks`. What is on the bar of the browser comes first, then folders with the rest.
pub fn chromium(json: &str) -> Option<Vec<Mark>> {
    fn children(v: &Value, deep: usize) -> Vec<Mark> {
        let all = v.get("children").and_then(|c| c.as_array()).filter(|_| deep < DEEP);
        let one = |v: &Value| {
            let name = v.get("name").and_then(|n| n.as_str()).unwrap_or("");
            match v.get("url").and_then(|u| u.as_str()) {
                Some(u) => link(name, u),
                None => folder(name, children(v, deep + 1)),
            }
        };
        all.into_iter().flatten().filter_map(one).collect()
    }
    let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let roots = v.get("roots")?;
    let of = |k: &str| roots.get(k).map_or(vec![], |r| children(r, 0));
    let mut out = of("bookmark_bar");
    out.extend(folder(tr("Other bookmarks"), of("other")));
    out.extend(folder(tr("From the phone"), of("synced")));
    Some(out)
}
/// The profiles in `Local State`: folder and name.
pub fn profiles(json: &str) -> BTreeMap<String, String> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let all = v.get("profile").and_then(|p| p.get("info_cache")).and_then(|c| c.as_object());
    all.into_iter().flatten().filter_map(|(k, p)| Some((k.clone(), p.get("name")?.as_str()?.to_string()))).collect()
}

/// Rows of the database of Firefox, in their order: id, parent, kind, title, address, and the id that is the same everywhere.
pub fn firefox(rows: &[Vec<String>]) -> Vec<Mark> {
    let mut by: BTreeMap<&str, Vec<&Vec<String>>> = BTreeMap::new();
    for r in rows.iter().filter(|r| r.len() == 6) {
        by.entry(&r[1]).or_default().push(r);
    }
    fn children(by: &BTreeMap<&str, Vec<&Vec<String>>>, id: &str, deep: usize) -> Vec<Mark> {
        let one = |r: &&Vec<String>| match r[2].as_str() {
            "1" => link(&r[3], &r[4]),
            "2" => folder(&r[3], children(by, &r[0], deep + 1)),
            _ => None,
        };
        by.get(id).filter(|_| deep < DEEP).into_iter().flatten().filter_map(one).collect()
    }
    let of = |guid: &str| rows.iter().find(|r| r.len() == 6 && r[5] == guid).map_or(vec![], |r| children(&by, &r[0], 0));
    let mut out = of("toolbar_____");
    out.extend(folder(tr("Bookmarks menu"), of("menu________")));
    out.extend(folder(tr("Other bookmarks"), of("unfiled_____")));
    out.extend(folder(tr("From the phone"), of("mobile______")));
    out
}

/// What is in the place the path leads to, and the names on the way. The first step is a source.
/// `None` if there is no such place any more.
pub fn at<'a>(all: &'a [Source], path: &[usize]) -> Option<(Vec<String>, &'a [Mark])> {
    let (first, rest) = path.split_first()?;
    let s = all.get(*first)?;
    let (mut names, mut marks) = (vec![s.name()], &s.marks[..]);
    for i in rest {
        let Mark::Folder { name, marks: m } = marks.get(*i)? else { return None };
        names.push(name.clone());
        marks = m;
    }
    Some((names, marks))
}
#[derive(Clone, Debug, PartialEq)]
pub struct Found<'a> {
    pub name: &'a str,
    pub url: &'a str,
    /// The folder it is in, or the browser.
    pub place: String,
}
/// Links with these words in their name, folder or address, the best first and each page once.
pub fn find<'a>(all: &'a [Source], query: &str, most: usize) -> Vec<Found<'a>> {
    fn walk<'a>(marks: &'a [Mark], place: &str, q: &str, out: &mut Vec<(i32, Found<'a>)>) {
        for m in marks {
            match m {
                Mark::Folder { name, marks } => walk(marks, name, q, out),
                Mark::Link { name, url } => {
                    let s = score(q, name).or_else(|| score(q, &format!("{name} {place} {}", host(url))).map(|s| s - 500));
                    out.extend(s.map(|s| (s, Found { name, url, place: place.into() })));
                }
            }
        }
    }
    let mut v = vec![];
    for s in all {
        walk(&s.marks, &s.name(), query, &mut v);
    }
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut seen = HashSet::new();
    v.into_iter().map(|x| x.1).filter(|f| seen.insert(f.url)).take(most).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(name: &str, url: &str) -> Mark {
        Mark::Link { name: name.into(), url: url.into() }
    }
    fn f(name: &str, marks: Vec<Mark>) -> Mark {
        Mark::Folder { name: name.into(), marks }
    }
    const FILE: &str = r#"{"checksum":"x","roots":{
        "bookmark_bar":{"type":"folder","name":"Bookmarks bar","children":[
            {"type":"url","name":"Rust","url":"https://www.rust-lang.org/"},
            {"type":"folder","name":"Home","children":[{"type":"url","name":"","url":"http://192.168.1.1/x"},{"type":"folder","name":"Empty","children":[]}]},
            {"type":"url","name":"Settings","url":"chrome://settings"},
            {"type":"url","name":"Script","url":"javascript:alert(1)"},
            {"type":"url","name":"A file","url":"file:///C:/x.exe"}]},
        "other":{"type":"folder","name":"Other","children":[{"type":"url","name":"Later","url":"HTTPS://example.com/a"}]},
        "synced":{"type":"folder","name":"Mobile","children":[]}},"version":1}"#;

    #[test]
    fn a_file_of_chromium() {
        let v = chromium(FILE).unwrap();
        assert_eq!(v, [l("Rust", "https://www.rust-lang.org/"), f("Home", vec![l("192.168.1.1", "http://192.168.1.1/x")]), f(tr("Other bookmarks"), vec![l("Later", "HTTPS://example.com/a")])]);
        assert_eq!(count(&v), 3);
        assert_eq!(chromium(r#"{"checksum":"","roots":{},"version":1}"#), Some(vec![]), "an account without any");
        assert_eq!((chromium("{"), chromium("[]"), chromium("")), (None, None, None));
        let names = profiles(r#"{"profile":{"info_cache":{"Default":{"name":"Ada"},"Profile 1":{"name":"Work"},"Odd":{}}}}"#);
        assert_eq!(names.into_iter().collect::<Vec<_>>(), [("Default".into(), "Ada".into()), ("Profile 1".into(), "Work".into())]);
        assert!(profiles("no").is_empty());
    }
    #[test]
    fn rows_of_firefox() {
        let r = |s: [&str; 6]| s.map(String::from).to_vec();
        let rows = [
            r(["1", "0", "2", "", "", "root________"]),
            r(["2", "1", "2", "menu", "", "menu________"]),
            r(["3", "1", "2", "toolbar", "", "toolbar_____"]),
            r(["4", "1", "2", "tags", "", "tags________"]),
            r(["9", "2", "1", "In the menu", "https://a.example/", "m"]),
            r(["7", "3", "2", "News", "", "n"]),
            r(["8", "3", "3", "", "", "a line"]),
            r(["5", "3", "1", "Query", "place:sort=8", "q"]),
            r(["6", "7", "1", "Paper", "https://b.example/", "p"]),
            r(["10", "4", "1", "Tagged", "https://c.example/", "t"]),
        ];
        assert_eq!(firefox(&rows), [f("News", vec![l("Paper", "https://b.example/")]), f(tr("Bookmarks menu"), vec![l("In the menu", "https://a.example/")])]);
        let round = [r(["3", "3", "2", "toolbar", "", "toolbar_____"]), r(["4", "3", "1", "A", "https://a.example/", "a"])];
        assert!(count(&firefox(&round)) > 0, "a folder in itself comes to an end");
    }
    #[test]
    fn places_and_search() {
        let of = |b: &str, p: &str| Source { browser: b.into(), profile: p.into(), marks: chromium(FILE).unwrap() };
        let all = [of("Brave", ""), of("Chrome", "Ada")];
        let (names, marks) = at(&all, &[1, 1]).unwrap();
        assert_eq!((names, marks.len()), (vec!["Chrome · Ada".to_string(), "Home".into()], 1));
        assert!(at(&all, &[]).is_none() && at(&all, &[2]).is_none() && at(&all, &[0, 0]).is_none() && at(&all, &[0, 1, 5]).is_none());
        let v = find(&all, "rust", 9);
        assert_eq!((v.len(), v[0].place.as_str()), (1, "Brave"), "the same page once");
        assert_eq!(find(&all, "example", 9)[0].name, "Later", "by its address");
        assert_eq!(find(&all, "home 192", 9).len(), 1, "by its folder");
        assert!(find(&all, "", 9).is_empty() && find(&all, "zzz", 9).is_empty());
        assert_eq!((host("https://www.example.com:80/x"), host("http://a@b.example?x"), host("odd")), ("example.com:80", "b.example", "odd"));
    }
}
