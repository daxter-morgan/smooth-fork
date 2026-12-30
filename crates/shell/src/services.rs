//! Behind the islands of services: asks Twitch and YouTube what is new, listens to the VPN and to Docker, opens the
//! cameras.
//! Each works only while its island is on the bar.
use crate::app::{App, Tick};
use crate::jobs::{Link, Msg};
use crate::keep;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::{Edge, Island};
use smooth_core::docker::{Engine, No, Order};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::search::encode;
use smooth_core::services::*;
use smooth_platform::{docker, log, util, vpn, web, webview};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::{Duration, Instant};

const TWITCH: &str = "twitch.dat";
const TUBE: &str = "youtube.dat";
/// All we ask for: whom the user follows.
const SCOPE: &str = "user%3Aread%3Afollows";
/// Seconds after which Twitch wants a key to be looked at again.
const CHECK: i64 = 55 * 60;
/// News older than this are none.
const STALE: Duration = Duration::from_secs(2 * 3600);

/// Counts up whenever the account changes. Work begun for another one is dropped.
static TURN: AtomicU64 = AtomicU64::new(0);

/// What this file keeps for itself.
#[derive(Default)]
pub struct Desk {
    login: Login,
    asking: bool,
    checked: i64,
    /// Who was live at the last look; nobody is told about those of the first.
    seen: Option<HashSet<String>>,
    vpn: Option<vpn::Watch>,
    docker: Option<docker::Watch>,
    tubing: bool,
    /// Where it comes from, what it is called, the rest, and since when it waits.
    untold: Vec<(Island, String, String, Instant)>,
}

/// What came of asking Twitch.
pub enum Said {
    /// The code to be typed in there.
    Invite(Invite),
    /// The user has let us in.
    In(Login),
    /// Nothing came of it, in the words of Twitch.
    No(String),
    /// Those who are live, if there was an answer; and the key, which may be a new one.
    Live(Option<Vec<Stream>>, Login),
    /// The key is not good any more.
    Out,
}

// Questions, on threads of their own.

/// Put the new key away at once: the old one is worth nothing any more.
fn put_away(l: &Login, turn: u64) {
    if TURN.load(SeqCst) == turn {
        log::check("saving the Twitch account", keep::here().save(TWITCH, l));
    }
}
fn invite_me(link: Link, client: String, turn: u64) {
    util::thread("twitch", move || {
        let say = |s: Said| {
            if TURN.load(SeqCst) == turn {
                link.send(Msg::Twitch(turn, s));
            }
        };
        let id = encode(&client);
        let i = match web::ask("https://id.twitch.tv/oauth2/device", &[], Some(&format!("client_id={id}&scopes={SCOPE}"))) {
            Ok((200, s)) => invite(&s),
            Ok((_, s)) => return say(Said::No(trouble(&s))),
            Err(_) => None,
        };
        let Some(i) = i else { return say(Said::No(String::new())) };
        say(Said::Invite(i.clone()));
        let form = format!("client_id={id}&scopes={SCOPE}&device_code={}&grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code", encode(&i.device));
        let until = Instant::now() + Duration::from_secs(i.lasts);
        while Instant::now() < until && TURN.load(SeqCst) == turn {
            std::thread::sleep(Duration::from_secs(i.every));
            match web::ask("https://id.twitch.tv/oauth2/token", &[], Some(&form)) {
                Ok((200, s)) => {
                    let Some((access, refresh)) = keys(&s) else { break };
                    let mut l = Login { client, access, refresh, ..Default::default() };
                    let Some((id, name)) = whose(&l.access).ok().flatten() else { break };
                    (l.id, l.name) = (id, name);
                    put_away(&l, turn);
                    return say(Said::In(l));
                }
                Ok((_, s)) if !["authorization_pending", "slow_down"].contains(&trouble(&s).as_str()) => return say(Said::No(trouble(&s))),
                _ => {}
            }
        }
        say(Said::No(String::new()));
    });
}
/// Whom the key belongs to; `None` if it is not good any more.
fn whose(access: &str) -> windows::core::Result<Option<(String, String)>> {
    let (code, s) = web::ask("https://id.twitch.tv/oauth2/validate", &[("Authorization", &format!("OAuth {access}"))], None)?;
    match code {
        200 => Ok(owner(&s)),
        401 => Ok(None),
        // The service is not well; that says nothing about the key.
        _ => Err(windows::Win32::Foundation::E_FAIL.into()),
    }
}
/// `Ok(false)`: the user has to let us in again.
fn renew(l: &mut Login, turn: u64) -> windows::core::Result<bool> {
    let form = format!("client_id={}&grant_type=refresh_token&refresh_token={}", encode(&l.client), encode(&l.refresh));
    let (code, s) = web::ask("https://id.twitch.tv/oauth2/token", &[], Some(&form))?;
    match (code, keys(&s)) {
        (200, Some((access, refresh))) => {
            (l.access, l.refresh) = (access, refresh);
            put_away(l, turn);
            Ok(true)
        }
        (400 | 401, _) => Ok(false),
        _ => Err(windows::Win32::Foundation::E_FAIL.into()),
    }
}
/// Everybody who is live; `Ok(None)` if the key does not open.
fn who(l: &Login) -> windows::core::Result<Option<Vec<Stream>>> {
    let (mut all, mut next) = (vec![], String::new());
    for _ in 0..5 {
        let url = format!("https://api.twitch.tv/helix/streams/followed?user_id={}&first=100{next}", encode(&l.id));
        let (code, s) = web::ask(&url, &[("Authorization", &format!("Bearer {}", l.access)), ("Client-Id", &l.client)], None)?;
        if code == 401 {
            return Ok(None);
        }
        let Some((v, more)) = streams(&s).filter(|_| code == 200) else { return Err(windows::Win32::Foundation::E_FAIL.into()) };
        all.extend(v);
        match more {
            Some(c) => next = format!("&after={}", encode(&c)),
            None => break,
        }
    }
    Ok(Some(all))
}
fn look(link: Link, mut l: Login, check: bool, turn: u64) {
    util::thread("twitch", move || {
        let mut ask = || -> windows::core::Result<Option<Vec<Stream>>> {
            let good = !check || whose(&l.access)?.is_some();
            if good {
                if let Some(v) = who(&l)? {
                    return Ok(Some(v));
                }
            }
            if renew(&mut l, turn)? {
                who(&l)
            } else {
                Ok(None)
            }
        };
        let s = match ask() {
            Ok(Some(v)) => Said::Live(Some(v), l),
            Ok(None) => Said::Out,
            Err(_) => Said::Live(None, l),
        };
        link.send(Msg::Twitch(turn, s));
    });
}

/// Ask about these channels, one after the other: nobody is in a hurry, and YouTube is not to be bothered.
fn listen(link: Link, ids: Vec<String>, mut known: BTreeMap<String, Known>) {
    util::thread("youtube", move || {
        let all = ids.into_iter().map(|id| {
            let k = known.remove(&id).unwrap_or_default();
            hear(id, &k)
        });
        let all = all.collect();
        link.send(Msg::Tube(all));
    });
}
fn hear(id: String, k: &Known) -> Heard {
    let now = util::now();
    let mut h = Heard { clips: web::get(&feed_url(&id, false)).ok().map(|x| clips(&x)), id, ..Default::default() };
    if !k.may_cast(now) {
        return h;
    }
    h.casts = match web::get(&feed_url(&h.id, true)) {
        Ok(x) => Some(clips(&x).into_iter().map(|c| c.id).collect()),
        Err(e) => web::missing(&e).then(Vec::new),
    };
    if h.casts.as_ref().is_some_and(|c| k.worth_a_look(c, now)) {
        h.live = is_live(&h.id);
        if h.live.is_none() {
            // Asked again next time.
            h.casts = None;
        }
    }
    h
}
/// The page has more than a million letters, and the answer is somewhere in the middle.
pub fn is_live(id: &str) -> Option<Live> {
    let mut next = 1 << 19;
    let page = web::get_until(&format!("https://www.youtube.com/channel/{id}/live"), |b| {
        let look = b.len() >= next;
        if look {
            next = b.len() + (1 << 16);
        }
        look && live(&String::from_utf8_lossy(b)).is_some()
    });
    live(&page.ok()?)
}

impl App {
    fn on_bar(&self, i: Island) -> bool {
        self.st.cfg.bar.has(i)
    }
    /// The program of the VPN speaks up whenever it is switched. Windows shows that by itself, so Windows is told.
    pub fn hush_vpn(&mut self) {
        let on = self.st.hush_vpn();
        self.st.notes.retain(|n| !(on && smooth_core::services::from_vpn(&n.aumid)));
        if !self.run.hands_off {
            util::thread("hush", move || smooth_platform::notify::silence(on, &smooth_core::services::VPN_SENDERS, smooth_core::services::from_vpn));
        }
        self.dirty |= topic::NOTES;
    }
    /// At the start, and whenever the settings have changed.
    pub fn services(&mut self) {
        self.hush_vpn();
        if self.on_bar(Island::Vpn) != self.desk.vpn.is_some() {
            self.st.vpn = Default::default();
            self.desk.vpn = self.on_bar(Island::Vpn).then(|| vpn::watch(self.link.post(Msg::Vpn)));
        }
        if self.on_bar(Island::Docker) != self.desk.docker.is_some() {
            self.st.docker = Default::default();
            self.desk.docker = self.on_bar(Island::Docker).then(|| docker::watch(self.link.post(Msg::Docker)));
        }
        if self.on_bar(Island::Twitch) && !self.waiting(Tick::Twitch) {
            if self.desk.login.access.is_empty() {
                self.desk.login = keep::here().load(TWITCH);
                if !self.desk.login.access.is_empty() {
                    self.st.twitch.door = Door::In(self.desk.login.name.clone());
                }
            }
            self.after(Tick::Twitch, 0);
        }
        if self.on_bar(Island::Youtube) && !self.waiting(Tick::Tube) {
            if self.st.tube.known.is_empty() {
                self.st.tube = keep::here().load(TUBE);
                self.st.tube_new = self.st.tube.looked;
            }
            self.after(Tick::Tube, 0);
        }
        self.dirty |= topic::SERVICES;
    }

    pub fn serve(&mut self, what: Serve) {
        match what {
            Serve::Join => self.join(),
            Serve::Leave => self.part(),
            Serve::Vpn => self.flip_vpn(),
            Serve::VpnWindow => {
                if !vpn::open() {
                    self.sorry(tr("ExpressVPN is not on this computer"), "");
                }
            }
            Serve::Camera(i) => self.camera(i),
            Serve::Dock(key, o) => self.dock(key, o),
            Serve::DockerWindow => self.docker_window(),
        }
        self.dirty |= topic::SERVICES;
    }

    // Twitch.

    fn join(&mut self) {
        let Some(client) = client_id(&self.st.cfg.services.twitch_id) else { return };
        let turn = TURN.fetch_add(1, SeqCst) + 1;
        self.st.twitch.door = Door::Knocking;
        invite_me(self.link.clone(), client, turn);
    }
    fn part(&mut self) {
        TURN.fetch_add(1, SeqCst);
        self.forget_twitch();
        self.st.twitch.door = Door::Out;
        let l = std::mem::take(&mut self.desk.login);
        if !l.access.is_empty() {
            // The key is not to be left lying around at Twitch either.
            util::thread("twitch", move || {
                let _ = web::ask("https://id.twitch.tv/oauth2/revoke", &[], Some(&format!("client_id={}&token={}", encode(&l.client), encode(&l.access))));
            });
        }
    }
    fn forget_twitch(&mut self) {
        let _ = std::fs::remove_file(util::data_dir().join(TWITCH));
        self.st.twitch.live.clear();
        (self.desk.seen, self.desk.asking) = (None, false);
    }
    pub fn twitch_tick(&mut self) {
        if !self.on_bar(Island::Twitch) {
            return;
        }
        self.after(Tick::Twitch, 90_000);
        // Nobody would see it. It is asked again when the screen is on.
        if self.desk.asking || self.desk.login.access.is_empty() || !self.visible {
            return;
        }
        self.desk.asking = true;
        let check = util::now() - self.desk.checked >= CHECK;
        if check {
            self.desk.checked = util::now();
        }
        look(self.link.clone(), self.desk.login.clone(), check, TURN.load(SeqCst));
    }
    pub fn twitch_said(&mut self, turn: u64, s: Said) {
        if turn != TURN.load(SeqCst) {
            return;
        }
        match s {
            Said::Invite(i) => {
                // The page knows the code already; it only has to be confirmed.
                util::open(&i.url);
                self.st.twitch.door = Door::Code(i.code, i.url);
            }
            Said::No(why) => self.st.twitch.door = Door::Shut(why),
            Said::In(l) => {
                self.st.twitch.door = Door::In(l.name.clone());
                (self.desk.login, self.desk.seen, self.desk.checked) = (l, None, util::now());
                self.desk.asking = false;
                self.later(Tick::Twitch, 0);
            }
            Said::Out => {
                self.forget_twitch();
                self.desk.login = Login::default();
                self.st.twitch.door = Door::Shut(tr("Twitch has signed you out").into());
            }
            Said::Live(v, l) => {
                (self.desk.login, self.desk.asking) = (l, false);
                self.st.twitch.silent = v.is_none();
                if let Some(v) = v {
                    let now: HashSet<String> = v.iter().map(|s| s.id.clone()).collect();
                    if let Some(old) = self.desk.seen.replace(now).filter(|_| self.st.cfg.services.twitch_tell) {
                        for s in v.iter().filter(|s| !old.contains(&s.id)) {
                            self.desk.untold.push((Island::Twitch, format!("{} {}", s.name, tr("is live")), if s.title.is_empty() { s.game.clone() } else { s.title.clone() }, Instant::now()));
                        }
                    }
                    self.st.twitch.live = v;
                    self.tell();
                }
            }
        }
        self.dirty |= topic::SERVICES;
    }

    // YouTube.

    pub fn tube_tick(&mut self) {
        if !self.on_bar(Island::Youtube) {
            return;
        }
        let all: Vec<String> = self.st.cfg.services.youtube.iter().map(|c| c.id.clone()).collect();
        // The lists themselves are renewed about every quarter of an hour.
        self.after(Tick::Tube, if all.len() > 30 { 20 } else { 10 } * 60_000);
        if !all.is_empty() && !self.desk.tubing && self.visible {
            self.desk.tubing = true;
            listen(self.link.clone(), all, self.st.tube.known.clone());
        }
    }
    pub fn tube_heard(&mut self, v: Vec<Heard>) {
        self.desk.tubing = false;
        self.st.tube_silent = !v.is_empty() && v.iter().all(|h| h.clips.is_none());
        let own: HashSet<String> = self.st.cfg.services.youtube.iter().map(|c| c.id.clone()).collect();
        let news = self.st.tube.take(v, util::now());
        self.st.tube.known.retain(|id, _| own.contains(id));
        if self.st.cfg.services.youtube_tell {
            let shorts = self.st.cfg.services.shorts;
            for n in news {
                let (title, body) = match n {
                    News::Clip(c) if shorts || !c.short => (c.channel, c.title),
                    News::Clip(_) => continue,
                    News::Live(id, _, title) => (format!("{} {}", self.st.channel_name(&id), tr("is live")), title),
                };
                self.desk.untold.push((Island::Youtube, title, body, Instant::now()));
            }
            self.tell();
        }
        self.keep_tube();
        // Some may have been added in the meantime.
        if own.iter().any(|id| !self.st.tube.known.contains_key(id)) && !self.st.tube_silent {
            self.later(Tick::Tube, 60_000);
        }
        self.dirty |= topic::SERVICES;
    }
    fn keep_tube(&self) {
        log::check("saving the YouTube videos", keep::here().save(TUBE, &self.st.tube));
    }
    /// The user has the list in front of them.
    pub fn tube_seen(&mut self) {
        self.st.tube_new = self.st.tube.looked;
        if !self.st.cfg.services.youtube.is_empty() {
            self.st.tube.looked = util::now();
            self.keep_tube();
        }
        self.dirty |= topic::SERVICES;
    }
    /// Those who are typed in: one, or a file with all subscriptions.
    pub fn add_channel(&mut self, text: &str) -> bool {
        let file = text.trim().trim_matches('"');
        if file.to_lowercase().ends_with(".csv") {
            let small = std::fs::metadata(file).is_ok_and(|m| m.len() < 4 << 20);
            let all = std::fs::read(file).ok().filter(|_| small).map(|b| subscriptions(&String::from_utf8_lossy(&b))).unwrap_or_default();
            if all.is_empty() {
                self.sorry(tr("There are no channels in this file"), "");
                return false;
            }
            self.new_channels(all);
            return true;
        }
        let Some(url) = channel_page(text) else {
            self.sorry(tr("This does not look like a channel"), tr("Try @name or the address of its page"));
            return false;
        };
        let post = self.link.post(Msg::Channel);
        util::thread("youtube", move || {
            let mut next = 1 << 19;
            let page = web::get_until(&url, |b| {
                let look = b.len() >= next;
                if look {
                    next = b.len() + (1 << 16);
                }
                look && channel(&String::from_utf8_lossy(b)).is_some_and(|c| !c.name.is_empty())
            });
            post(page.ok().and_then(|p| channel(&p)));
        });
        true
    }
    pub fn channel_found(&mut self, c: Option<Channel>) {
        match c {
            Some(c) => self.new_channels(vec![c]),
            None => self.sorry(tr("This channel was not found"), tr("Try @name or the address of its page")),
        }
    }
    fn new_channels(&mut self, v: Vec<Channel>) {
        self.set(|c| c.services.youtube.extend(v));
        self.later(Tick::Tube, 0);
    }

    // The VPN.

    fn flip_vpn(&mut self) {
        if self.st.vpn_busy.is_some() || self.st.vpn.0 == Vpn::Missing {
            return;
        }
        let on = !self.st.vpn.0.wanted();
        self.st.vpn_busy = Some(on);
        self.st.vpn_error.clear();
        let post = self.link.post(Msg::Switched);
        util::thread("vpn", move || post(vpn::switch(on)));
    }
    pub fn vpn_switched(&mut self, r: Result<(), String>) {
        self.st.vpn_busy = None;
        if let Err(e) = r {
            self.say_from(tr("ExpressVPN did not answer"), &e, Island::Vpn);
            self.st.vpn_error = if e.is_empty() { tr("ExpressVPN did not answer").into() } else { e };
        }
        self.dirty |= topic::SERVICES;
    }

    // Docker.

    /// How long ago something began is only told when it is asked for.
    pub fn open_docker(&mut self) {
        self.st.docker.error.clear();
        self.st.docker.sure = None;
        let post = self.link.post(Msg::Docker);
        util::thread("docker look", move || post(docker::look()));
    }
    pub fn docker_said(&mut self, e: Engine) {
        if !self.on_bar(Island::Docker) {
            return;
        }
        let d = &mut self.st.docker;
        if matches!(e, Engine::Ready(_)) {
            d.waking = None;
        }
        if d.engine != e {
            d.engine = e;
            self.dirty |= topic::SERVICES;
        }
    }
    fn docker_window(&mut self) {
        if !docker::open() {
            return self.sorry(tr("Docker Desktop is not on this computer"), "");
        }
        if self.st.docker.engine == Engine::Asleep {
            self.st.docker.waking = Some(Instant::now());
        }
    }
    fn dock(&mut self, key: u64, o: Order) {
        let d = &mut self.st.docker;
        let Some(id) = d.engine.all().iter().find(|c| c.key() == key).map(|c| c.id.clone()) else { return };
        let sure = d.sure.take().is_some_and(|s| s == id);
        if !d.busy.insert(id.clone()) {
            return;
        }
        d.error.clear();
        let link = self.link.clone();
        util::thread("docker order", move || {
            let r = docker::carry_out(&id, o, sure);
            link.send(Msg::Docked(id, r));
        });
    }
    pub fn docked(&mut self, id: &str, r: Result<(), No>) {
        let d = &mut self.st.docker;
        d.busy.remove(id);
        match r {
            Ok(()) => {}
            Err(No::Vanishes) => d.sure = Some(id.into()),
            Err(No::Said(e)) => {
                d.error = if e.is_empty() { tr("Docker did not answer").into() } else { e };
                let e = d.error.clone();
                if self.panel() != Some(&What::Widget(Island::Docker)) {
                    self.say_from("Docker", &e, Island::Docker);
                }
            }
        }
        self.dirty |= topic::SERVICES;
    }

    // Cameras.

    /// Show this one, or close the window if it is the one in it.
    fn camera(&mut self, i: usize) {
        if self.st.camera_on == Some(i) {
            return webview::close();
        }
        let s = self.st.cfg.services.clone();
        let Some(c) = s.cameras.get(i) else { return };
        let monitor = self.shown.panel.as_ref().map_or_else(|| self.here(), |p| p.monitor);
        let Some(o) = self.screen(monitor) else { return };
        let (m, gap) = (&o.m, (12.0 * o.m.scale) as i32);
        let bar = (64.0 * m.scale) as i32;
        let usual = if s.camera_size.0 > 0 { s.camera_size } else { ((860.0 * m.scale) as i32, (600.0 * m.scale) as i32) };
        let (w, h) = (usual.0.clamp(320, m.w - 2 * gap), usual.1.clamp(240, m.h - bar - 2 * gap));
        // Above its island, as a panel would be.
        let mid = o.island(Island::Cameras).map_or(m.w / 2, |r| (r.cx() * m.scale) as i32);
        let x = m.x + (mid - w / 2).clamp(gap, m.w - w - gap);
        let y = if self.st.cfg.bar.edge == Edge::Top { m.y + bar + gap } else { m.y + m.h - bar - h };
        let look = webview::Look { name: c.name.clone(), url: c.url.clone(), home: util::data_dir().join("pages"), at: (x, y, w, h), dark: self.st.pal.dark, on_top: s.camera_on_top };
        webview::open(look, self.link.post(Msg::Page));
        self.st.camera_on = Some(i);
        self.set(|c| c.services.camera = i);
        self.close(false);
    }
    pub fn page(&mut self, e: webview::Event) {
        match e {
            webview::Event::Opened => {}
            webview::Event::Closed(size) => {
                self.st.camera_on = None;
                if let Some(s) = size {
                    self.set(|c| c.services.camera_size = s);
                }
            }
            webview::Event::Failed => {
                self.st.camera_on = None;
                self.sorry(tr("The page could not be opened"), tr("It needs WebView2, a part of Windows"));
            }
        }
        self.dirty |= topic::SERVICES;
    }
    /// The settings are left behind the fields they are typed into.
    pub fn service_field(&mut self, f: Field, text: &str) {
        let done = match f {
            Field::Channel => self.add_channel(text),
            Field::CameraPage => match Camera::parse(text) {
                Some(c) => {
                    self.set(|s| {
                        if !s.services.cameras.contains(&c) {
                            s.services.cameras.push(c)
                        }
                    });
                    true
                }
                None => {
                    self.sorry(tr("This page cannot be shown"), tr("It has to start with https://, or be in your own network"));
                    false
                }
            },
            _ => false,
        };
        if done {
            self.st.drafts.insert(f, TextBox::default());
            self.set_field(None);
        }
        self.dirty |= topic::VIEW;
    }

    /// What is new, as soon as somebody can hear it.
    pub fn tell(&mut self) {
        self.desk.untold.retain(|n| n.3.elapsed() < STALE);
        if self.desk.untold.is_empty() || self.not_now(smooth_core::notice::Notice::Live) || util::idle_seconds() >= 180 {
            return;
        }
        let from = self.desk.untold[0].0;
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.desk.untold).into_iter().partition(|n| n.0 == from);
        self.desk.untold = later;
        match &now[..] {
            [n] => self.say_from(&n.1, &n.2, from),
            all => {
                let names = all.iter().map(|n| n.1.as_str()).collect::<Vec<_>>().join(", ");
                self.say_from(if from == Island::Twitch { "Twitch" } else { "YouTube" }, &names, from)
            }
        }
    }
}
