//! Looking for GIFs and pictures: where, how to ask, and what the answers mean.
use crate::search::encode;
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Klipy,
    Giphy,
    /// Wikimedia Commons. The only one that answers without a key.
    #[default]
    Commons,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Gifs,
    Stickers,
    Images,
}
impl Source {
    pub const ALL: [Source; 3] = [Source::Klipy, Source::Giphy, Source::Commons];
    pub fn name(self) -> &'static str {
        match self {
            Source::Klipy => "KLIPY",
            Source::Giphy => "GIPHY",
            Source::Commons => "Wikimedia",
        }
    }
    pub fn kinds(self) -> &'static [Kind] {
        match self {
            Source::Klipy => &[Kind::Gifs, Kind::Stickers, Kind::Images],
            Source::Giphy => &[Kind::Gifs, Kind::Stickers],
            Source::Commons => &[Kind::Gifs, Kind::Images],
        }
    }
    /// Where a key is to be had, if one is needed.
    pub fn door(self) -> Option<&'static str> {
        match self {
            Source::Klipy => Some("https://partner.klipy.com/api-keys"),
            Source::Giphy => Some("https://developers.giphy.com/dashboard/"),
            Source::Commons => None,
        }
    }
    /// Whether it has something to show before anything was typed.
    pub fn trends(self) -> bool {
        self != Source::Commons
    }
}
/// Kept encrypted, away from the settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub klipy: String,
    pub giphy: String,
}
impl Keys {
    pub fn of(&self, s: Source) -> &str {
        match s {
            Source::Klipy => &self.klipy,
            Source::Giphy => &self.giphy,
            Source::Commons => "",
        }
    }
    pub fn set(&mut self, s: Source, key: String) {
        match s {
            Source::Klipy => self.klipy = key,
            Source::Giphy => self.giphy = key,
            Source::Commons => {}
        }
    }
    pub fn open(&self, s: Source) -> bool {
        s.door().is_none() || !self.of(s).is_empty()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GifCfg {
    pub source: Source,
    pub kind: Kind,
}
impl GifCfg {
    /// Not every place has every kind.
    pub fn kind(&self) -> Kind {
        if self.source.kinds().contains(&self.kind) {
            self.kind
        } else {
            Kind::Gifs
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gif {
    pub title: String,
    /// Who made it and on what terms, where that is known.
    pub credit: String,
    /// A small one to look at, and the one that is copied.
    pub small: String,
    pub full: String,
    /// What is handed on as a link.
    pub link: String,
    pub w: f32,
    pub h: f32,
}

/// One that stands on the screen, in pixels of the desktop.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Floating {
    pub id: u32,
    pub gif: Gif,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    /// How much of it is seen, in percent.
    pub fade: u8,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub keys: Keys,
    pub out: Vec<Floating>,
}

/// So many come at a time.
pub const PAGE: u32 = 24;
/// What is copied should not be larger than this; many chats take no more.
const HEAVY: f64 = 8e6;

/// The address that answers. The first page is 0; without words it is what everybody likes at the moment.
pub fn ask(s: Source, k: Kind, key: &str, words: &str, page: u32, polish: bool) -> String {
    let (key, q) = (encode(key), encode(words.trim()));
    let way = if q.is_empty() { "trending" } else { "search" };
    let words = if q.is_empty() { String::new() } else { format!("&q={q}") };
    match s {
        Source::Klipy => {
            let kind = match k {
                Kind::Gifs => "gifs",
                Kind::Stickers => "stickers",
                Kind::Images => "static-memes",
            };
            let locale = if polish { "pl_PL" } else { "en_US" };
            format!("https://api.klipy.com/api/v1/{key}/{kind}/{way}?page={}&per_page={PAGE}&content_filter=medium&locale={locale}{words}", page + 1)
        }
        Source::Giphy => {
            let kind = if k == Kind::Stickers { "stickers" } else { "gifs" };
            let lang = if polish { "pl" } else { "en" };
            format!("https://api.giphy.com/v1/{kind}/{way}?api_key={key}&limit={PAGE}&offset={}&rating=pg-13&lang={lang}{words}", page * PAGE)
        }
        Source::Commons => {
            let only = if k == Kind::Images { "filetype:bitmap -filemime:image/gif" } else { "filemime:image/gif" };
            format!(
                "https://commons.wikimedia.org/w/api.php?action=query&format=json&formatversion=2&generator=search&gsrnamespace=6&gsrlimit={PAGE}&gsroffset={}&gsrsearch={q}%20{}&prop=imageinfo&iiprop=url%7Csize%7Cmime%7Cextmetadata&iiextmetadatafilter=LicenseShortName%7CArtist&iiurlwidth=250",
                page * PAGE,
                encode(only)
            )
        }
    }
}

/// What was found, and whether there is more; or what went wrong, in the words of the service.
pub fn answer(s: Source, text: &str) -> Result<(Vec<Gif>, bool), String> {
    let v: Value = serde_json::from_str(text).map_err(|_| String::new())?;
    let all = |v: &Value, f: fn(&Value) -> Option<Gif>| v.as_array().map(|a| a.iter().filter_map(f).collect::<Vec<_>>());
    match s {
        Source::Klipy => {
            let d = &v["data"];
            all(&d["data"], klipy).map(|a| (a, d["has_next"].as_bool().unwrap_or(false)))
        }
        Source::Giphy => {
            let p = &v["pagination"];
            let more = number(&p["offset"]) + number(&p["count"]) < number(&p["total_count"]).min(4999.0);
            all(&v["data"], giphy).filter(|_| number(&v["meta"]["status"]) == 200.0).map(|a| (a, more))
        }
        Source::Commons if v["error"].is_object() => None,
        Source::Commons => {
            // They come in any order, each with its place.
            let mut pages = v["query"]["pages"].as_array().cloned().unwrap_or_default();
            pages.sort_by_key(|p| p["index"].as_i64());
            Some((pages.iter().filter_map(commons).collect(), v["continue"].is_object()))
        }
    }
    .ok_or_else(|| trouble(&v))
}
fn trouble(v: &Value) -> String {
    [&v["errors"]["message"][0], &v["meta"]["msg"], &v["error"]["info"], &v["message"]].into_iter().find_map(|m| m.as_str()).unwrap_or("").chars().take(200).collect()
}
/// Some write numbers as text.
fn number(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0.0)
}
/// Nothing is fetched over an open line.
fn address(v: &Value) -> Option<String> {
    v.as_str().filter(|u| u.starts_with("https://")).map(String::from)
}
fn klipy(v: &Value) -> Option<Gif> {
    // Newer formats are smaller, but Windows does not play them.
    let of = |size: &str| ["gif", "png", "jpg"].into_iter().map(|f| &v["file"][size][f]).find(|p| p["url"].is_string());
    let small = of("sm").or_else(|| of("xs")).or_else(|| of("md"))?;
    let full = of("hd").filter(|p| number(&p["size"]) <= HEAVY).or_else(|| of("md")).unwrap_or(small);
    let url = address(&full["url"])?;
    Some(Gif {
        title: v["title"].as_str().unwrap_or("").trim().into(),
        credit: String::new(),
        small: address(&small["url"])?,
        link: url.clone(),
        full: url,
        w: number(&small["width"]) as f32,
        h: number(&small["height"]) as f32,
    })
}
fn giphy(v: &Value) -> Option<Gif> {
    let i = &v["images"];
    let small = &i["fixed_width"];
    let full = Some(&i["original"]).filter(|p| number(&p["size"]) <= HEAVY).unwrap_or(&i["downsized"]);
    Some(Gif {
        title: v["title"].as_str().unwrap_or("").trim().into(),
        credit: v["username"].as_str().unwrap_or("").into(),
        small: address(&small["url"])?,
        full: address(&full["url"]).or_else(|| address(&i["original"]["url"]))?,
        link: address(&v["url"])?,
        w: number(&small["width"]) as f32,
        h: number(&small["height"]) as f32,
    })
}
fn commons(p: &Value) -> Option<Gif> {
    let i = &p["imageinfo"][0];
    let mime = i["mime"].as_str()?;
    if !matches!(mime, "image/gif" | "image/jpeg" | "image/png") {
        return None;
    }
    let (url, small) = (address(&i["url"])?, address(&i["thumburl"])?);
    // Their servers make smaller ones in a few sizes; what is not large has none.
    let wide = number(&i["width"]);
    let sized = |w: u32| small.contains("/250px-").then(|| small.replacen("/250px-", &format!("/{w}px-"), 1));
    let full = match mime {
        "image/gif" if number(&i["size"]) > HEAVY && wide > 500.0 => sized(500),
        "image/gif" => None,
        _ if wide > 1280.0 => sized(1280),
        _ => None,
    };
    let title = p["title"].as_str()?.trim_start_matches("File:");
    let of = |k: &str| words(i["extmetadata"][k]["value"].as_str().unwrap_or(""));
    Some(Gif {
        title: title.rsplit_once('.').map_or(title, |t| t.0).into(),
        credit: [of("Artist"), of("LicenseShortName")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "),
        full: full.unwrap_or(url),
        small,
        link: address(&i["descriptionurl"])?,
        w: number(&i["thumbwidth"]) as f32,
        h: number(&i["thumbheight"]) as f32,
    })
}
/// The text of a scrap of a web page.
fn words(html: &str) -> String {
    let mut inside = false;
    let plain: String = html
        .chars()
        .filter(|c| {
            match c {
                '<' => inside = true,
                '>' => {
                    inside = false;
                    return false;
                }
                _ => {}
            }
            !inside
        })
        .collect();
    let plain = plain.replace("&amp;", "&").replace("&quot;", "\"").replace("&#039;", "'").replace("&nbsp;", " ");
    plain.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
}

/// An address or a file somebody has already, typed in instead of words.
pub fn own(text: &str) -> Option<Gif> {
    let t = text.trim().trim_matches('"');
    let web = t.len() > 12 && t.starts_with("https://") && !t.contains(char::is_whitespace);
    let b = t.as_bytes();
    let file = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    if !web && !file {
        return None;
    }
    let name = t.split(['?', '#']).next().unwrap_or(t).trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(t);
    let name = name.rsplit_once('.').map_or(name, |n| n.0);
    Some(Gif { title: name.into(), small: t.into(), full: t.into(), link: t.into(), w: 4.0, h: 3.0, ..Gif::default() })
}

/// A name for its file, without anything a file must not be called.
pub fn file_name(title: &str) -> String {
    let s: String = title.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { ' ' }).collect();
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(48).collect();
    let s = s.trim();
    // Some names belong to devices, whatever comes after them.
    let taken = ["con", "prn", "aux", "nul"].contains(&s.to_lowercase().as_str()) || s.len() == 4 && ["com", "lpt"].contains(&s[..3].to_lowercase().as_str());
    if s.is_empty() || taken {
        "picture".into()
    } else {
        s.into()
    }
}

/// Places in columns, each under the shortest one so far, and how high it all is.
pub fn columns(all: &[Gif], width: f32, n: usize, gap: f32) -> (Vec<Rect>, f32) {
    let w = (width - gap * (n as f32 - 1.0)) / n as f32;
    let mut down = vec![0.0f32; n];
    let places = all
        .iter()
        .map(|g| {
            let shape = if g.w > 0.0 && g.h > 0.0 { g.h / g.w } else { 1.0 };
            let h = (w * shape.clamp(0.45, 1.7)).round();
            let i = (0..n).min_by(|a, b| down[*a].total_cmp(&down[*b])).unwrap_or(0);
            let r = rect(i as f32 * (w + gap), down[i], w, h);
            down[i] += h + gap;
            r
        })
        .collect();
    (places, (down.into_iter().fold(0.0, f32::max) - gap).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn klipy_answers() {
        let one = |size: u32| {
            format!(
                r#"{{"title":" Hello ","file":{{"hd":{{"gif":{{"url":"https://static.klipy.com/a/hd.gif","width":498,"height":498,"size":{size}}}}},
                "md":{{"gif":{{"url":"https://static.klipy.com/a/md.gif","size":9}}}},"sm":{{"webp":{{"url":"https://x/y.webp"}},"gif":{{"url":"https://static.klipy.com/a/sm.gif","width":220,"height":110}}}}}}}}"#
            )
        };
        let (v, more) = answer(Source::Klipy, &format!(r#"{{"result":true,"data":{{"data":[{},{},{{"type":"ad"}}],"has_next":true}}}}"#, one(4_000_000), one(9_000_000))).unwrap();
        assert!(more && v.len() == 2);
        assert_eq!((v[0].title.as_str(), v[0].small.as_str(), v[0].w, v[0].h), ("Hello", "https://static.klipy.com/a/sm.gif", 220.0, 110.0));
        assert!(v[0].full.ends_with("hd.gif") && v[1].full.ends_with("md.gif"), "not too heavy");
        assert_eq!(answer(Source::Klipy, r#"{"result":false,"errors":{"message":["The provided API key is invalid."]}}"#), Err("The provided API key is invalid.".into()));
    }
    #[test]
    fn giphy_answers() {
        let t = r#"{"data":[{"title":"Cat","username":"ada","url":"https://giphy.com/gifs/1","images":{"fixed_width":{"url":"https://media.giphy.com/s.gif","width":"200","height":"150"},
            "original":{"url":"https://media.giphy.com/o.gif","size":"99"},"downsized":{"url":"https://media.giphy.com/d.gif"}}},
            {"title":"open line","url":"https://giphy.com/2","images":{"fixed_width":{"url":"http://media.giphy.com/s.gif"}}}],"pagination":{"offset":0,"count":24,"total_count":80},"meta":{"status":200}}"#;
        let (v, more) = answer(Source::Giphy, t).unwrap();
        assert!(more && v.len() == 1);
        assert_eq!((v[0].full.as_str(), v[0].link.as_str(), v[0].w), ("https://media.giphy.com/o.gif", "https://giphy.com/gifs/1", 200.0));
        assert_eq!(answer(Source::Giphy, r#"{"data":[],"meta":{"status":401,"msg":"Unauthorized"}}"#), Err("Unauthorized".into()));
    }
    #[test]
    fn wikimedia_answers() {
        let page = |i: u32, mime: &str, size: u32, w: u32| {
            format!(
                r#"{{"title":"File:Thai cat.v2.{i}","index":{i},"imageinfo":[{{"mime":"{mime}","size":{size},"width":{w},"url":"https://upload.wikimedia.org/o{i}","thumburl":"https://thumb.wikimedia.org/250px-c","thumbwidth":250,"thumbheight":180,
                "descriptionurl":"https://commons.wikimedia.org/{i}","extmetadata":{{"Artist":{{"value":"<a href=\"//x\">Ada &amp; Ola</a>"}},"LicenseShortName":{{"value":"CC BY-SA 3.0"}}}}}}]}}"#
            )
        };
        let t = format!(
            r#"{{"continue":{{"gsroffset":24}},"query":{{"pages":[{},{},{},{}]}}}}"#,
            page(3, "image/jpeg", 9, 4000),
            page(1, "image/gif", 9, 549),
            page(2, "image/gif", 9_000_000, 1200),
            page(4, "image/tiff", 9, 9)
        );
        let (v, more) = answer(Source::Commons, &t).unwrap();
        assert!(more);
        assert_eq!(v.iter().map(|g| g.full.as_str()).collect::<Vec<_>>(), ["https://upload.wikimedia.org/o1", "https://thumb.wikimedia.org/500px-c", "https://thumb.wikimedia.org/1280px-c"]);
        assert_eq!((v[0].title.as_str(), v[0].credit.as_str()), ("Thai cat.v2", "Ada & Ola, CC BY-SA 3.0"));
        assert_eq!(answer(Source::Commons, r#"{"batchcomplete":true}"#), Ok((vec![], false)));
        assert!(answer(Source::Commons, "<html>").is_err());
    }
    #[test]
    fn questions_are_well_formed() {
        for s in Source::ALL {
            for k in s.kinds() {
                let u = ask(s, *k, "a/b", "żółty kot & pies", 1, true);
                assert!(u.starts_with("https://") && u.is_ascii() && !u.contains([' ', '"']) && !u.contains("a/b"), "{u}");
                assert!(!u.contains("trending") && ask(s, *k, "k", " ", 0, false).contains("trending") == s.trends());
            }
        }
        assert!(ask(Source::Klipy, Kind::Gifs, "k", "x", 1, false).contains("page=2"));
        assert!(ask(Source::Giphy, Kind::Gifs, "k", "x", 1, false).contains("offset=24"));
    }
    #[test]
    fn what_somebody_has_already() {
        assert_eq!(own(" https://a.example/x/dance.gif?k=1 ").unwrap().title, "dance");
        assert_eq!(own(r#""C:\Pictures\my cat.gif""#).unwrap().title, "my cat");
        for t in ["cat", "http://a.example/x.gif", r"\\server\share\x.gif", "https://", "c: drive"] {
            assert_eq!(own(t), None, "{t}");
        }
    }
    #[test]
    fn names_of_files_are_harmless() {
        assert_eq!(file_name(r#"..\..\a/b: "c"?"#), "a b c");
        for t in ["", "...", "CON", "com1"] {
            assert_eq!(file_name(t), "picture");
        }
        assert!(file_name(&"ż ".repeat(200)).chars().count() <= 48);
    }
    #[test]
    fn columns_fill_evenly() {
        let g = |w, h| Gif { w, h, ..Gif::default() };
        let (r, high) = columns(&[g(100.0, 100.0), g(200.0, 100.0), g(1.0, 90.0), g(0.0, 0.0)], 210.0, 2, 10.0);
        assert_eq!((r[0], r[1]), (rect(0.0, 0.0, 100.0, 100.0), rect(110.0, 0.0, 100.0, 50.0)));
        assert_eq!((r[2].x, r[2].y, r[2].h), (110.0, 60.0, 170.0), "under the shorter one, and not endlessly high");
        assert_eq!((r[3].x, r[3].y, high), (0.0, 110.0, 230.0));
        assert_eq!(columns(&[], 210.0, 2, 10.0).1, 0.0);
    }
}
