//! What other services say: who is live on Twitch, what is new on YouTube, whether the VPN is on, and which
//! pages with cameras may be shown. Only reading; whoever asks them is elsewhere.
use crate::date::{Date, DAY};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Seconds of a moment such as `2026-05-14T16:29:00Z` or `…+02:00`, in UTC.
pub fn moment(s: &str) -> Option<i64> {
    let day = Date::parse(s.get(..10)?)?;
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let t = day.days() * DAY + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    let zone = s.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let away = match zone.as_bytes().first() {
        Some(b'+' | b'-') => {
            let two = |a: usize| zone.get(a..a + 2)?.parse::<i64>().ok();
            let m = two(1)? * 3600 + two(4).unwrap_or(0) * 60;
            if zone.starts_with('-') {
                -m
            } else {
                m
            }
        }
        _ => 0,
    };
    Some(t - away)
}

// The VPN.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vpn {
    /// Nothing has been heard yet, or the program that knows does not answer.
    #[default]
    Unknown,
    /// It is not on this computer.
    Missing,
    Off,
    /// On its way, in either direction.
    Turning(bool),
    On,
    /// It should be on, but the connection is gone.
    Broken,
}
impl Vpn {
    /// One line of `expressvpnctl monitor connectionstate`.
    pub fn parse(line: &str) -> Option<Vpn> {
        Some(match line.trim() {
            "Connected" => Vpn::On,
            "Disconnected" => Vpn::Off,
            "Connecting" | "Reconnecting" | "DisconnectingToReconnect" => Vpn::Turning(true),
            "Disconnecting" => Vpn::Turning(false),
            "Interrupted" => Vpn::Broken,
            _ => return None,
        })
    }
    /// Whether a click means to switch it off.
    pub fn wanted(self) -> bool {
        matches!(self, Vpn::On | Vpn::Turning(true) | Vpn::Broken)
    }
}
/// `usa-new-jersey-1` in words.
pub fn region(s: &str) -> String {
    let word = |w: &str| match w {
        "usa" | "uk" | "uae" => w.to_uppercase(),
        w => crate::i18n::capital(w),
    };
    s.trim().split('-').filter(|w| !w.is_empty()).map(word).collect::<Vec<_>>().join(" ")
}

// Twitch.

/// Somebody who is live.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub id: String,
    pub login: String,
    pub name: String,
    pub title: String,
    pub game: String,
    pub viewers: u64,
    pub since: i64,
}
/// What the user types in at twitch.tv/activate.
#[derive(Clone, Debug, PartialEq)]
pub struct Invite {
    pub device: String,
    pub code: String,
    pub url: String,
    /// Seconds between questions, and until it is over.
    pub every: u64,
    pub lasts: u64,
}
/// The key to an account. Never to be shown or written down in the open.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Login {
    pub client: String,
    pub access: String,
    /// Good for one time only; each answer brings the next.
    pub refresh: String,
    pub id: String,
    pub name: String,
}
fn json(s: &str) -> Option<Value> {
    serde_json::from_str(s).ok()
}
fn str_of(v: &Value, k: &str) -> Option<String> {
    v.get(k)?.as_str().map(String::from)
}
/// Names in addresses have only these.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
/// The id of a program registered with Twitch.
pub fn client_id(s: &str) -> Option<String> {
    let s = s.trim();
    (s.len() >= 20 && plain(s)).then(|| s.to_string())
}
pub fn invite(s: &str) -> Option<Invite> {
    let v = json(s)?;
    let url = str_of(&v, "verification_uri").filter(|u| u.starts_with("https://www.twitch.tv/") || u.starts_with("https://twitch.tv/"))?;
    let n = |k: &str, d: u64| v.get(k).and_then(|x| x.as_u64()).unwrap_or(d);
    Some(Invite { device: str_of(&v, "device_code")?, code: str_of(&v, "user_code")?, url, every: n("interval", 5).clamp(2, 60), lasts: n("expires_in", 1800).min(3600) })
}
/// The two keys in an answer.
pub fn keys(s: &str) -> Option<(String, String)> {
    let v = json(s)?;
    Some((str_of(&v, "access_token")?, str_of(&v, "refresh_token")?))
}
/// Whom a key belongs to: id and name.
pub fn owner(s: &str) -> Option<(String, String)> {
    let v = json(s)?;
    Some((str_of(&v, "user_id").filter(|i| plain(i))?, str_of(&v, "login")?))
}
/// What went wrong, in the words of the service.
pub fn trouble(s: &str) -> String {
    json(s).and_then(|v| str_of(&v, "message")).unwrap_or_default().chars().take(200).collect()
}
/// Those who are live, and where the next page begins.
pub fn streams(s: &str) -> Option<(Vec<Stream>, Option<String>)> {
    let v = json(s)?;
    let of = |x: &Value| {
        let t = |k: &str| str_of(x, k).unwrap_or_default();
        Some(Stream {
            id: str_of(x, "id")?,
            login: str_of(x, "user_login").filter(|l| plain(l))?,
            name: t("user_name"),
            title: t("title"),
            game: t("game_name"),
            viewers: x.get("viewer_count").and_then(|n| n.as_u64()).unwrap_or(0),
            since: moment(&t("started_at")).unwrap_or(0),
        })
    };
    let all = v.get("data")?.as_array()?.iter().filter_map(of).collect();
    Some((all, v.get("pagination").and_then(|p| str_of(p, "cursor")).filter(|c| !c.is_empty())))
}

// YouTube.

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Channel {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub at: i64,
    pub short: bool,
}
impl Clip {
    pub fn url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.id)
    }
}
fn is_channel(s: &str) -> bool {
    s.len() == 24 && s.starts_with("UC") && plain(s)
}
/// The page that tells which channel the user means: an id, an @handle, or an address of either.
pub fn channel_page(text: &str) -> Option<String> {
    let t = text.trim();
    let path = ["https://", "http://"].iter().find_map(|p| t.strip_prefix(p)).unwrap_or(t);
    let ours = ["www.youtube.com/", "m.youtube.com/", "youtube.com/"].iter().find_map(|p| path.strip_prefix(p));
    // An address of something else is not a handle.
    if ours.is_none() && (path != t || path.contains('/')) {
        return None;
    }
    let path = ours.unwrap_or(path);
    let mut parts = path.split(['/', '?', '#']);
    let first = parts.next()?;
    let good = |s: &str| (!s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_alphanumeric() || "_-.·%".contains(c))).then(|| s.to_string());
    let to = match first {
        "channel" => parts.next().filter(|s| is_channel(s)).map(|s| format!("channel/{s}"))?,
        "c" | "user" => format!("{first}/{}", good(parts.next()?)?),
        s if is_channel(s) => format!("channel/{s}"),
        s => format!("@{}", good(s.strip_prefix('@').unwrap_or(s))?),
    };
    // Handles can be in any script; addresses cannot.
    Some(format!(
        "https://www.youtube.com/{}",
        to.split('/').map(|p| p.strip_prefix('@').map_or_else(|| p.to_string(), |h| format!("@{}", crate::search::encode(&unescape_url(h))))).collect::<Vec<_>>().join("/")
    ))
}
fn unescape_url(s: &str) -> String {
    let mut out = vec![];
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match s.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(c) => {
                out.push(c);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.into())
}
fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let from = s.find(a)? + a.len();
    let rest = &s[from..];
    Some(&rest[..rest.find(b)?])
}
/// `&amp;` and its kin. The ampersand comes last, or `&amp;lt;` would turn into a bracket.
fn unescape(s: &str) -> String {
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&apos;", "'"), ("&amp;", "&")].iter().fold(s.to_string(), |s, (a, b)| s.replace(a, b)).trim().to_string()
}
fn name(s: &str) -> String {
    unescape(s).chars().filter(|c| !c.is_control()).take(300).collect()
}
/// The page of a channel says which one it is.
pub fn channel(html: &str) -> Option<Channel> {
    let id = between(html, "<link rel=\"canonical\" href=\"https://www.youtube.com/channel/", "\"")?;
    is_channel(id).then(|| Channel { id: id.into(), name: between(html, "<meta property=\"og:title\" content=\"", "\"").map(name).unwrap_or_default() })
}
/// The list of everything a channel shows, and the one of its broadcasts only.
pub fn feed_url(id: &str, broadcasts: bool) -> String {
    let base = "https://www.youtube.com/feeds/videos.xml";
    match id.strip_prefix("UC").filter(|_| broadcasts) {
        Some(rest) => format!("{base}?playlist_id=UULV{rest}"),
        None => format!("{base}?channel_id={id}"),
    }
}
/// What is in such a list, the newest first.
pub fn clips(xml: &str) -> Vec<Clip> {
    let one = |e: &str| {
        Some(Clip {
            id: between(e, "<yt:videoId>", "<").filter(|i| plain(i))?.into(),
            title: name(between(e, "<title>", "</title>")?),
            channel: between(e, "<name>", "</name>").map(name).unwrap_or_default(),
            at: moment(between(e, "<published>", "<")?)?,
            short: e.contains("youtube.com/shorts/"),
        })
    };
    let mut all: Vec<Clip> = xml.split("<entry>").skip(1).take(50).filter_map(one).collect();
    all.sort_by_key(|c| std::cmp::Reverse(c.at));
    all
}
#[derive(Clone, Debug, PartialEq)]
pub enum Live {
    No,
    /// Announced, and for when; 0 if that is not said.
    Soon(i64),
    /// The video and its title.
    Now(String, String),
}
/// What the page `/live` of a channel says; `None` while there is not enough of it to tell.
/// It leads to the broadcast if there is one, and to the channel if not.
pub fn live(html: &str) -> Option<Live> {
    let to = between(html, "<link rel=\"canonical\" href=\"https://www.youtube.com/", "\"")?;
    let Some(id) = to.strip_prefix("watch?v=").filter(|i| plain(i)) else { return Some(Live::No) };
    // The rest of the page talks about other videos too.
    let about = between(html, "\"videoDetails\":{", "\"isLiveContent\":")?;
    if about.contains("\"isLive\":true") {
        return Some(Live::Now(id.into(), between(html, "<meta name=\"title\" content=\"", "\"").map(name).unwrap_or_default()));
    }
    let at = || between(html, "\"scheduledStartTime\":\"", "\"").and_then(|t| t.parse().ok()).unwrap_or(0);
    Some(if about.contains("\"isUpcoming\":true") { Live::Soon(at()) } else { Live::No })
}
/// The channels in `subscriptions.csv`, as Google Takeout writes it: id, address, name.
pub fn subscriptions(csv: &str) -> Vec<Channel> {
    let one = |l: &str| {
        let mut p = l.trim().trim_start_matches('\u{feff}').splitn(3, ',');
        let id = p.next().filter(|i| is_channel(i))?;
        let name = p.nth(1).unwrap_or("").trim();
        let name = name.strip_prefix('"').and_then(|n| n.strip_suffix('"')).map_or(name.to_string(), |n| n.replace("\"\"", "\""));
        Some(Channel { id: id.into(), name })
    };
    csv.lines().filter_map(one).collect()
}

/// What is known about one channel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    /// Its latest videos, and the ids of its latest broadcasts.
    pub clips: Vec<Clip>,
    pub casts: Vec<String>,
    /// The broadcast that is on: video and title.
    pub live: Option<(String, String)>,
    /// One is announced for this moment.
    pub soon: Option<i64>,
    /// When the broadcasts were asked for, in UTC.
    pub asked: i64,
}
/// What was heard this time; `None` where nothing was, so what was known stays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    pub id: String,
    pub clips: Option<Vec<Clip>>,
    pub casts: Option<Vec<String>>,
    pub live: Option<Live>,
}
/// Everything known about the channels. It is kept, so that what came while the computer was off is new.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tube {
    pub known: BTreeMap<String, Known>,
    /// When the user looked last.
    pub looked: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Clip(Clip),
    /// The channel, the video and its title.
    Live(String, String, String),
}
/// Older ones may be new to us, but not to anybody else.
const FRESH: i64 = 2 * DAY;
impl Tube {
    /// Take in what was heard. Whatever is worth telling comes back; the first time nothing is.
    pub fn take(&mut self, heard: Vec<Heard>, now: i64) -> Vec<News> {
        let mut news = vec![];
        for h in heard {
            let first = !self.known.contains_key(&h.id);
            if first && h.clips.is_none() {
                continue;
            }
            let k = self.known.entry(h.id.clone()).or_default();
            if let Some(clips) = h.clips {
                let had = |c: &Clip| k.clips.iter().any(|x| x.id == c.id);
                if !first {
                    news.extend(clips.iter().filter(|c| !had(c) && now - c.at < FRESH).cloned().map(News::Clip));
                }
                k.clips = clips;
            }
            if let Some(casts) = h.casts {
                (k.casts, k.asked) = (casts, now);
            }
            if let Some(live) = h.live {
                k.soon = if let Live::Soon(at) = live { Some(at) } else { None };
                let on = if let Live::Now(id, title) = live { Some((id, title)) } else { None };
                if let Some((id, title)) = on.as_ref().filter(|n| !first && k.live.as_ref().map(|o| &o.0) != Some(&n.0)) {
                    news.push(News::Live(h.id, id.clone(), title.clone()));
                }
                k.live = on;
            }
        }
        news
    }
    /// The videos of these channels, the newest first.
    pub fn latest(&self, channels: &[Channel], shorts: bool) -> Vec<&Clip> {
        let mut v: Vec<_> = channels.iter().filter_map(|c| self.known.get(&c.id)).flat_map(|k| &k.clips).filter(|c| shorts || !c.short).collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.at));
        v
    }
    pub fn unseen(&self, channels: &[Channel], shorts: bool) -> usize {
        self.latest(channels, shorts).iter().filter(|c| c.at > self.looked).count()
    }
}
impl Known {
    /// Is it time to ask for its broadcasts? One that never had any is asked once a day.
    pub fn may_cast(&self, now: i64) -> bool {
        !self.casts.is_empty() || now - self.asked >= DAY
    }
    /// The page that tells whether one is on is large. Nothing can have begun unless there is something new in
    /// the list, something announced for about now, or something on already, which may be over.
    pub fn worth_a_look(&self, casts: &[String], now: i64) -> bool {
        self.live.is_some() || self.soon.is_some_and(|t| now > t - 600) || casts.iter().any(|c| !self.casts.contains(c))
    }
}

// Cameras.

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Camera {
    pub name: String,
    pub url: String,
}
pub const RING: &str = "https://account.ring.com/account/dashboard";
impl Camera {
    pub fn ring() -> Camera {
        Camera { name: "Ring".into(), url: RING.into() }
    }
    /// From what the user typed: `ring`, an address, or a name and an address.
    pub fn parse(text: &str) -> Option<Camera> {
        let t = text.trim();
        if t.eq_ignore_ascii_case("ring") {
            return Some(Camera::ring());
        }
        let at = t.find("https://").or_else(|| t.find("http://"))?;
        let (name, url) = (t[..at].trim(), t[at..].trim());
        if !may_show(url) || url.contains(char::is_whitespace) {
            return None;
        }
        let name = if name.is_empty() { host(url)?.trim_start_matches("www.").to_string() } else { name.to_string() };
        Some(Camera { name, url: url.into() })
    }
}
fn host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1.split(['/', '?', '#', '\\']).next()?.rsplit('@').next()?;
    // An address of version 6 has colons of its own.
    let h = if rest.starts_with('[') { rest.split_inclusive(']').next()? } else { rest.split(':').next()? };
    (!h.is_empty()).then_some(h)
}
/// Pages travel encrypted. Only what stays in the house may do without: few cameras of one's own can do it.
pub fn may_show(url: &str) -> bool {
    let low = url.to_ascii_lowercase();
    let Some(h) = host(&low) else { return false };
    if low.starts_with("https://") {
        return true;
    }
    let near = |ip: std::net::Ipv4Addr| ip.is_private() || ip.is_loopback() || ip.is_link_local();
    low.starts_with("http://") && (h == "localhost" || h == "[::1]" || h.ends_with(".local") || h.parse().is_ok_and(near))
}

/// The names under which ExpressVPN speaks. Windows may not have met them yet.
pub const VPN_SENDERS: [&str; 2] = ["ExpressVPN.Desktop", "ExpressVPN.Desktop.Window"];
/// Whether a notification comes from the VPN on this PC, by the id or path of its sender. One about a phone is another matter.
pub fn from_vpn(sender: &str) -> bool {
    let s = sender.to_lowercase();
    s.contains("expressvpn") && !s.contains("yourphone")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_speaks_for_the_vpn() {
        for s in ["ExpressVPN.Desktop", "ExpressVPN.Desktop.Window", r"{7C5A40EF}\ExpressVPN\expressvpn-ui\ExpressVPNNotificationService.exe"] {
            assert!(from_vpn(s), "{s}");
        }
        assert!(!from_vpn("Microsoft.YourPhone_x!YourPhoneNotifications_com.expressvpn.vpn"));
        assert!(!from_vpn("Discord"));
    }

    #[test]
    fn moments() {
        assert_eq!(moment("1970-01-02T00:00:01Z"), Some(86401));
        assert_eq!(moment("2026-12-16T20:46:53+00:00"), moment("2026-12-16T22:46:53.123+02:00"));
        assert_eq!(moment("2026-12-16T20:46:53-05:30"), moment("2026-12-17T02:16:53Z"));
        assert_eq!((moment("soon"), moment("2026-12-16"), moment("")), (None, None, None));
    }
    #[test]
    fn the_vpn_speaks_in_words() {
        assert_eq!(Vpn::parse("Disconnected\r\n"), Some(Vpn::Off));
        assert_eq!(Vpn::parse("DisconnectingToReconnect"), Some(Vpn::Turning(true)));
        assert_eq!(Vpn::parse("Error: no answer"), None);
        assert!(Vpn::Broken.wanted() && Vpn::Turning(true).wanted() && !Vpn::Turning(false).wanted() && !Vpn::Unknown.wanted());
        assert_eq!(region("usa-new-jersey-1\n"), "USA New Jersey 1");
    }
    #[test]
    fn who_is_live() {
        let s = r#"{"data":[{"id":"41","user_id":"1","user_login":"ada","user_name":"Ada","game_name":"Chess","title":"Hi & bye","viewer_count":78,"started_at":"2026-05-14T15:04:30Z"},
            {"id":"42","user_login":"../x","user_name":"Bad"}],"pagination":{"cursor":"abc"}}"#;
        let (v, next) = streams(s).unwrap();
        assert_eq!((v.len(), v[0].login.as_str(), v[0].viewers, next.as_deref()), (1, "ada", 78, Some("abc")), "a name that leads elsewhere is left out");
        assert_eq!(streams(r#"{"data":[],"pagination":{}}"#), Some((vec![], None)));
        assert_eq!(streams(r#"{"status":401,"message":"Invalid OAuth token"}"#), None);
        assert_eq!(trouble(r#"{"status":400,"message":"authorization_pending"}"#), "authorization_pending");
    }
    #[test]
    fn the_way_into_twitch() {
        let s = |u: &str| format!(r#"{{"device_code":"d","expires_in":1800,"interval":5,"user_code":"ABCDEFGH","verification_uri":"{u}"}}"#);
        assert_eq!(invite(&s("https://www.twitch.tv/activate?public=true&device-code=ABCDEFGH")).map(|i| (i.code, i.every)), Some(("ABCDEFGH".into(), 5)));
        assert_eq!(invite(&s("https://www.twitch.tv.evil.example/activate")), None);
        assert_eq!(keys(r#"{"access_token":"a","refresh_token":"r","scope":["user:read:follows"]}"#), Some(("a".into(), "r".into())));
        assert_eq!(owner(r#"{"client_id":"x","login":"ada","user_id":"141981764"}"#), Some(("141981764".into(), "ada".into())));
        assert_eq!((client_id(" hof5gwx0su6owfnys0yan9c87zr6t "), client_id("my app")), (Some("hof5gwx0su6owfnys0yan9c87zr6t".into()), None));
    }
    #[test]
    fn channels_in_any_form() {
        let id = "UCSJ4gkVC6NrvII8umztf0Ow";
        let by_id = Some(format!("https://www.youtube.com/channel/{id}"));
        assert_eq!(channel_page(id), by_id);
        assert_eq!(channel_page(&format!("https://youtube.com/channel/{id}/videos?x=1")), by_id);
        for t in ["@NASA", "NASA", "https://www.youtube.com/@NASA/live", "m.youtube.com/@NASA?si=1"] {
            assert_eq!(channel_page(t).as_deref(), Some("https://www.youtube.com/@NASA"), "{t}");
        }
        assert_eq!(channel_page("https://www.youtube.com/user/nasa").as_deref(), Some("https://www.youtube.com/user/nasa"));
        assert_eq!(channel_page("@żółw").as_deref(), channel_page("@%C5%BC%C3%B3%C5%82w").as_deref());
        for t in ["", "two words", "https://example.com/@NASA", "https://www.youtube.com/channel/short"] {
            assert_eq!(channel_page(t), None, "{t}");
        }
        let page = format!(r#"<link rel="canonical" href="https://www.youtube.com/channel/{id}"><meta property="og:title" content="Lofi &amp; Girl">"#);
        assert_eq!(channel(&page), Some(Channel { id: id.into(), name: "Lofi & Girl".into() }));
        assert_eq!(channel("<html>"), None);
        let csv = format!("Channel Id,Channel Url,Channel Title\n{id},http://www.youtube.com/channel/{id},\"Lofi, \"\"Girl\"\"\"\n\n");
        assert_eq!(subscriptions(&csv), [Channel { id: id.into(), name: "Lofi, \"Girl\"".into() }]);
        assert!(feed_url(id, true).ends_with("playlist_id=UULVSJ4gkVC6NrvII8umztf0Ow") && feed_url(id, false).ends_with(id));
    }
    #[test]
    fn a_feed() {
        let e = |id: &str, day: &str, kind: &str| {
            format!("<entry><yt:videoId>{id}</yt:videoId><title>A &amp;lt; B</title><link href=\"https://www.youtube.com/{kind}{id}\"/><author><name>Ada</name></author><published>{day}T10:00:00+00:00</published></entry>")
        };
        let v = clips(&format!("<feed><title>Ada</title>{}{}{}</feed>", e("a", "2026-05-01", "watch?v="), e("b", "2026-05-03", "shorts/"), e("c\"d", "2026-05-04", "watch?v=")));
        assert_eq!(v.iter().map(|c| (c.id.as_str(), c.short)).collect::<Vec<_>>(), [("b", true), ("a", false)]);
        assert_eq!((v[0].title.as_str(), v[0].channel.as_str()), ("A &lt; B", "Ada"));
    }
    #[test]
    fn live_or_not() {
        let page = |to: &str, about: &str| {
            format!(r#"<link rel="canonical" href="https://www.youtube.com/{to}"><meta name="title" content="Hi"> "videoDetails":{{"videoId":"x",{about}"isLiveContent":true}} "isLive":true"#)
        };
        assert_eq!(live(&page("watch?v=x1", "\"isLive\":true,")), Some(Live::Now("x1".into(), "Hi".into())));
        assert_eq!(live(&page("watch?v=x1", "\"isUpcoming\":true,")), Some(Live::Soon(0)));
        assert_eq!(live(&format!("\"scheduledStartTime\":\"1800000000\"{}", page("watch?v=x1", "\"isUpcoming\":true,"))), Some(Live::Soon(1_800_000_000)));
        assert_eq!(live(&page("watch?v=x1", "")), Some(Live::No), "others on the page do not count");
        assert_eq!(live(&page("channel/UC1", "")), Some(Live::No));
        assert_eq!((live("<html>"), live(r#"<link rel="canonical" href="https://www.youtube.com/watch?v=x1">"#)), (None, None), "not enough yet");
    }
    #[test]
    fn only_news_is_told() {
        let now = 1000 * DAY;
        let clip = |id: &str, at: i64| Clip { id: id.into(), at, ..Default::default() };
        let heard = |clips: Vec<Clip>, live: Option<Live>| Heard { id: "c".into(), clips: Some(clips), casts: Some(vec![]), live };
        let mut t = Tube { looked: now - 100, ..Default::default() };
        let on = || Some(Live::Now("v".into(), "Hi".into()));
        assert_eq!(t.take(vec![Heard { id: "c".into(), ..Default::default() }], now), []);
        assert!(t.known.is_empty(), "nor is it known when there was no answer");
        assert_eq!(t.take(vec![heard(vec![clip("a", now - 50)], None)], now), [], "the first time everything is new, so nothing is");
        let all = vec![clip("b", now - 5), clip("a", now - 50), clip("old", now - 9 * DAY)];
        assert_eq!(t.take(vec![heard(all.clone(), on())], now), [News::Clip(clip("b", now - 5)), News::Live("c".into(), "v".into(), "Hi".into())]);
        assert_eq!(t.take(vec![heard(all, on())], now), []);
        assert_eq!(t.take(vec![Heard { id: "c".into(), ..Default::default() }], now), [], "no answer changes nothing");
        assert!(t.known["c"].live.is_some());
        let own = [Channel { id: "c".into(), name: String::new() }];
        assert_eq!((t.unseen(&own, true), t.unseen(&[], true)), (2, 0));
        t.take(vec![heard(vec![], Some(Live::No))], now);
        assert_eq!(t.known["c"].live, None);
    }
    #[test]
    fn the_large_page_is_asked_for_seldom() {
        let list = ["a".to_string()];
        let mut k = Known { casts: list.to_vec(), ..Default::default() };
        assert!(!k.worth_a_look(&list, 0) && k.worth_a_look(&["b".into(), "a".into()], 0));
        k.soon = Some(5000);
        assert!(!k.worth_a_look(&list, 4000) && k.worth_a_look(&list, 4500));
        let k = Known { asked: 5 * DAY, ..Default::default() };
        assert!(!k.may_cast(5 * DAY + 60) && k.may_cast(6 * DAY));
    }
    #[test]
    fn pages_with_cameras() {
        assert_eq!(Camera::parse(" RING "), Some(Camera::ring()));
        assert_eq!(Camera::parse("Front door https://nvr.example.com/a?b=1").map(|c| c.name), Some("Front door".into()));
        assert_eq!(Camera::parse("http://192.168.1.20:8123/cams").map(|c| c.name), Some("192.168.1.20".into()));
        for bad in
            ["http://example.com", "http://8.8.8.8/", "http://192.168.1.20.example.com/", "http://192.168.1.2@example.com/", "file:///c:/x", "javascript:alert(1)", "https://", "door", "https://a b"]
        {
            assert_eq!(Camera::parse(bad), None, "{bad}");
        }
        assert!(may_show(RING) && may_show("http://home.local/") && !may_show("http://example.com\\@192.168.1.1/"));
    }
}
