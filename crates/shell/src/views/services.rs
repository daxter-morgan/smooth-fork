//! The panels of the services: cameras, Twitch, YouTube, the VPN and Docker.
use super::widgets::{title, PAD};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Painter;
use smooth_core::color::{rgb, Color};
use smooth_core::config::{Config, Island};
use smooth_core::date::span;
use smooth_core::docker::{Container, Engine, Life, Order};
use smooth_core::i18n::tr;
use smooth_core::services::{Clip, Stream, Vpn};
use smooth_core::{rect, Rect};
use std::rc::Rc;

const W: f32 = 420.0;
const ROW: f32 = 58.0;
/// More of them nobody scrolls through.
const MOST: usize = 40;

pub fn glyph(i: Island) -> char {
    match i {
        Island::Cameras => g::CAMERA,
        Island::Twitch => g::LIVE,
        Island::Youtube => g::VIDEO,
        Island::Docker => g::BOX,
        _ => g::SHIELD,
    }
}
fn settings() -> Act {
    Act::Open(What::Settings(Page::Services))
}
pub fn vpn_words(st: &State) -> &'static str {
    match (st.vpn_busy, st.vpn.0) {
        (_, Vpn::Turning(true)) => tr("Connecting…"),
        (_, Vpn::Turning(false)) => tr("Disconnecting…"),
        (Some(true), Vpn::Off | Vpn::Unknown) => tr("Connecting…"),
        (Some(false), Vpn::On | Vpn::Broken) => tr("Disconnecting…"),
        (_, Vpn::On) => tr("Protected"),
        (_, Vpn::Off) => tr("Not protected"),
        (_, Vpn::Broken) => tr("Connection lost"),
        (_, Vpn::Missing) => tr("ExpressVPN is not on this computer"),
        (_, Vpn::Unknown) => tr("ExpressVPN is not running"),
    }
}
pub fn vpn_color(st: &State) -> Color {
    let c = st.pal;
    match st.vpn.0 {
        _ if st.vpn_busy.is_some() => c.warn,
        Vpn::On => c.good,
        Vpn::Turning(_) => c.warn,
        Vpn::Broken => c.bad,
        _ => c.dim,
    }
}
pub fn docker_words(st: &State) -> String {
    match &st.docker.engine {
        Engine::Ready(all) => {
            let on = st.docker.engine.running();
            format!("{on} {}, {} {}", tr("running"), all.len() - on, tr("idle"))
        }
        Engine::Missing => tr("Docker Desktop is not on this computer").into(),
        Engine::Asleep if !waking(st) => tr("Docker is not running").into(),
        Engine::Unknown => String::new(),
        _ => tr("Docker is starting…").into(),
    }
}
pub fn docker_color(st: &State) -> Color {
    let (c, e) = (st.pal, &st.docker.engine);
    match e {
        _ if e.all().iter().any(|x| x.sick) => c.warn,
        _ if e.running() > 0 => c.good,
        _ => c.dim,
    }
}
/// What the expanded island says: always something, also when nothing is going on.
pub fn more(st: &State, i: Island, words: &str) -> String {
    let s = &st.cfg.services;
    match i {
        Island::Docker => {
            let on: Vec<_> = st.docker.engine.all().iter().filter(|c| c.life != Life::Idle).map(|c| c.name.as_str()).collect();
            match words {
                "" => tr("One moment…").into(),
                _ if on.is_empty() => words.into(),
                _ => format!("{words}: {}", on.join(", ")),
            }
        }
        Island::Youtube if s.youtube.is_empty() => tr("No channels yet").into(),
        Island::Youtube => {
            let first = casts(st).first().map(|c| format!("{} – {}", c.0, c.2)).or_else(|| latest(st).first().map(|c| format!("{} – {}", c.channel, c.title)));
            [words.to_string(), first.unwrap_or_default()].into_iter().filter(|t| !t.is_empty()).reduce(|a, b| format!("{a}: {b}")).unwrap_or_else(|| tr("Nothing new").into())
        }
        Island::Twitch if words.is_empty() && !matches!(st.twitch.door, Door::In(_)) => tr("Not signed in").into(),
        Island::Twitch if words.is_empty() => tr("Nobody is live").into(),
        // The one the button next to it opens.
        Island::Cameras if words.is_empty() => s.cameras.get(s.camera).map_or(tr("No cameras yet").into(), |c| c.name.clone()),
        _ => words.into(),
    }
}
/// It has been told to start, not too long ago.
fn waking(st: &State) -> bool {
    st.docker.waking.is_some_and(|t| t.elapsed().as_secs() < 180)
}
/// Two headings at most: those that run, and those that do not.
fn headings(all: &[Container]) -> usize {
    let idle = all.iter().filter(|c| c.life == Life::Idle).count();
    (idle > 0) as usize + (idle < all.len()) as usize
}
const HEADING: f32 = 26.0;

/// The broadcasts that are on, on YouTube: channel, video and title.
pub fn casts(st: &State) -> Vec<(&str, &str, &str)> {
    let s = &st.cfg.services;
    s.youtube.iter().filter_map(|c| Some((c.name.as_str(), st.tube.known.get(&c.id)?.live.as_ref()?))).map(|(n, l)| (n, l.0.as_str(), l.1.as_str())).collect()
}
fn latest(st: &State) -> Vec<&Clip> {
    let s = &st.cfg.services;
    st.tube.latest(&s.youtube, s.shorts).into_iter().take(MOST).collect()
}
fn count(st: &State, i: Island) -> usize {
    match i {
        Island::Cameras => st.cfg.services.cameras.len(),
        Island::Twitch => st.twitch.live.len(),
        Island::Youtube => casts(st).len() + latest(st).len(),
        _ => 0,
    }
}
fn foot(st: &State, i: Island) -> f32 {
    match i {
        Island::Docker => 48.0 + if st.docker.error.is_empty() { 0.0 } else { 38.0 },
        Island::Cameras => 104.0,
        _ => 0.0,
    }
}
pub fn size(st: &State, ctx: Ctx, i: Island) -> (f32, f32) {
    let h = match i {
        Island::Vpn => 74.0 + 52.0 + if st.vpn_error.is_empty() { 0.0 } else { 22.0 },
        Island::Docker => {
            let all = st.docker.engine.all();
            (all.len() as f32 * ROW + headings(all) as f32 * HEADING).max(150.0) + foot(st, i)
        }
        _ => (count(st, i) as f32 * ROW).max(if i == Island::Cameras { ROW } else { 196.0 }) + foot(st, i),
    };
    (W, (PAD * 2.0 + 34.0 + h).min(600.0).min(ctx.h - 90.0))
}

/// The signs of Twitch and YouTube, in their own colours. `false`: this one has none.
pub fn logo(p: &Painter, i: Island, r: Rect) -> bool {
    let white = rgb(0xffffff);
    match i {
        Island::Twitch => {
            // Drawn on a square of 24.
            let r = r.center(r.w.min(r.h), r.w.min(r.h));
            let k = r.w / 24.0;
            let put = |v: &[(f32, f32)], c| p.polygon(&v.iter().map(|q| (r.x + q.0 * k, r.y + q.1 * k)).collect::<Vec<_>>(), c);
            let purple = rgb(0x9146ff);
            put(&[(6.0, 0.0), (22.3, 0.0), (22.3, 12.0), (14.6, 19.7), (11.1, 19.7), (6.9, 24.0), (6.9, 19.7), (1.7, 19.7), (1.7, 4.3)], purple);
            put(&[(6.9, 1.7), (20.6, 1.7), (20.6, 11.1), (17.1, 14.6), (13.7, 14.6), (10.7, 17.6), (10.7, 14.6), (6.9, 14.6)], white);
            put(&[(11.6, 4.7), (13.3, 4.7), (13.3, 9.9), (11.6, 9.9)], purple);
            put(&[(16.3, 4.7), (18.0, 4.7), (18.0, 9.9), (16.3, 9.9)], purple);
        }
        Island::Youtube => {
            let w = r.w.min(r.h * 1.42);
            let r = r.center(w, w / 1.42);
            p.fill(r, r.h * 0.25, rgb(0xff0000));
            let at = |x: f32, y: f32| (r.x + r.w * x, r.y + r.h * y);
            p.polygon(&[at(0.4, 0.286), at(0.4, 0.714), at(0.66, 0.5)], white);
        }
        _ => return false,
    }
    true
}

/// Title, and the way to the settings.
fn head(ui: &mut Ui, a: &mut Rect, i: Island, s: &str, right: &str) {
    let gear = rect(a.right() - 28.0, a.y - 3.0, 30.0, 30.0);
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), settings());
    let mut t = rect(a.x, a.y, a.w - 36.0, a.h);
    if logo(ui.p, i, rect(t.x, t.y, 24.0, 24.0).center(22.0, 20.0)) {
        t.cut_left(32.0);
    }
    title(ui, &mut t, s, right);
    a.cut_top(34.0);
}
/// Nothing to show yet, and what to do about it.
fn begin(ui: &mut Ui, mut a: Rect, i: Island, s: &str, sub: &str, button: Option<(&str, Act)>) {
    let b = a.cut_bottom(if button.is_some() { 44.0 } else { 0.0 });
    let q = a.center(a.w - 40.0, 78.0);
    let ours = logo(ui.p, i, rect(q.x, q.y - 4.0, q.w, 30.0));
    ui.empty(a, if ours { ' ' } else { glyph(i) }, s, sub);
    if let Some((l, act)) = button {
        ui.button(b.center(230.0, 38.0), None, l, Kind::Primary, act);
    }
}
pub fn draw(ui: &mut Ui, i: Island) {
    let mut a = ui.p.area().inset(PAD, PAD);
    match i {
        Island::Cameras => cameras(ui, a),
        Island::Twitch => {
            let st = ui.st;
            let name = if let Door::In(n) = &st.twitch.door { n.as_str() } else { "" };
            head(ui, &mut a, Island::Twitch, "Twitch", name);
            match &st.twitch.door {
                Door::In(_) if st.twitch.live.is_empty() && st.twitch.silent => begin(ui, a, i, tr("Twitch does not answer"), tr("It is asked again in a moment"), None),
                Door::In(_) if st.twitch.live.is_empty() => begin(ui, a, i, tr("Nobody is live"), tr("Those you follow appear here"), None),
                Door::In(_) => ui.out.body = Some((a, count(st, i) as f32 * ROW)),
                Door::Code(code, url) => {
                    let mut b = a.cut_bottom(44.0);
                    b.cut_top(4.0);
                    ui.center(tr("Confirm this code on the page that has opened"), a.cut_top(40.0), 13.0, 400, ui.c.dim);
                    ui.center(code, a, 32.0, 600, ui.c.text);
                    ui.button(b.center(230.0, 38.0), None, tr("Open the page again"), Kind::Normal, Act::Url(url.clone()));
                }
                Door::Knocking => begin(ui, a, i, tr("Asking Twitch…"), "", None),
                Door::Shut(why) => begin(ui, a, i, tr("Not connected"), why, Some((tr("Connect"), Act::Serve(Serve::Join)))),
                Door::Out if st.cfg.services.twitch_id.is_empty() => begin(ui, a, i, tr("Not connected"), tr("It takes a free Client ID, once"), Some((tr("Set it up"), settings()))),
                Door::Out => begin(ui, a, i, tr("Not connected"), tr("See who is live among those you follow"), Some((tr("Connect"), Act::Serve(Serve::Join)))),
            }
        }
        Island::Youtube => {
            let st = ui.st;
            head(ui, &mut a, Island::Youtube, "YouTube", "");
            let n = count(st, i);
            if st.cfg.services.youtube.is_empty() {
                begin(ui, a, i, tr("No channels yet"), tr("No account is needed, only their names"), Some((tr("Add channels"), settings())));
            } else if n > 0 {
                ui.out.body = Some((a, n as f32 * ROW));
            } else if st.tube_silent {
                begin(ui, a, i, tr("YouTube does not answer"), tr("It is asked again in a moment"), None);
            } else {
                begin(ui, a, i, tr("Nothing here yet"), tr("New videos appear here"), None);
            }
        }
        Island::Docker => docker(ui, a),
        _ => vpn(ui, a),
    }
}
fn docker(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let ready = matches!(st.docker.engine, Engine::Ready(_));
    head(ui, &mut a, Island::Docker, "Docker", &if ready { docker_words(st) } else { String::new() });
    let mut f = a.cut_bottom(foot(st, Island::Docker));
    if !st.docker.error.is_empty() {
        ui.para(&st.docker.error, f.cut_top(38.0).inset(4.0, 2.0), 12.0, c.warn);
    }
    let i = Island::Docker;
    match &st.docker.engine {
        Engine::Ready(all) if all.is_empty() => begin(ui, a, i, tr("No containers"), tr("Those you make in Docker appear here"), None),
        Engine::Ready(all) => ui.out.body = Some((a, all.len() as f32 * ROW + headings(all) as f32 * HEADING)),
        Engine::Missing => return begin(ui, a, i, tr("Docker Desktop is not on this computer"), "", None),
        Engine::Asleep if !waking(st) => begin(ui, a, i, tr("Docker is not running"), tr("Its containers rest until it does"), None),
        Engine::Unknown => {}
        _ => begin(ui, a, i, tr("Docker is starting…"), tr("This can take a minute"), None),
    }
    let asleep = st.docker.engine == Engine::Asleep && !waking(st);
    let (l, k) = if asleep { (tr("Start Docker Desktop"), Kind::Primary) } else { (tr("Open Docker Desktop"), Kind::Normal) };
    ui.button(f.cut_bottom(40.0), Some(if asleep { g::PLAY } else { g::WINDOW }), l, k, Act::Serve(Serve::DockerWindow));
}
/// A container, with its buttons on the right.
fn container(ui: &mut Ui, r: Rect, x: &Container) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(r, 14.0, c.card);
    let mut r = r.inset(10.0, 0.0);
    let busy = st.docker.busy.contains(&x.id);
    let col = match x.life {
        _ if busy || x.sick => c.warn,
        Life::Running => c.good,
        Life::Paused | Life::Between => c.warn,
        Life::Idle => c.dim,
    };
    let i = r.cut_left(34.0).center(34.0, 34.0);
    ui.p.circle(i.cx(), i.cy(), 17.0, col.alpha(0.18));
    ui.p.icon(g::BOX, i, 15.0, col);
    r.cut_left(11.0);
    if !busy {
        let of = |s: &str| format!("{s}: {}", x.name);
        let order = |o| Act::Serve(Serve::Dock(x.key(), o));
        let mut put = |gl: char, l: &str, act: Act| {
            let b = r.cut_right(32.0).center(32.0, 32.0);
            ui.icon_button(b, gl, &of(l), act).tip = Some(l.into());
        };
        match x.life {
            Life::Idle => put(g::PLAY, tr("Start"), order(Order::Start)),
            _ => put(g::STOP, tr("Stop"), order(Order::Stop)),
        }
        match x.life {
            Life::Running => put(g::RESTART, tr("Restart"), order(Order::Restart)),
            Life::Paused => put(g::PLAY, tr("Resume"), order(Order::Resume)),
            _ => {}
        }
        if let Some(p) = x.port {
            put(g::GLOBE, tr("Open in the browser"), Act::Url(format!("http://localhost:{p}")));
        }
        r.cut_right(6.0);
    }
    let sure = st.docker.sure.as_ref() == Some(&x.id);
    let sub = match () {
        _ if busy => tr("One moment…").to_string(),
        _ if sure => tr("Stopping deletes it. Click again if you are sure").into(),
        _ => [x.status.as_str(), &x.from].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · "),
    };
    ui.text(&x.name, rect(r.x, r.cy() - 18.0, r.w, 19.0), 13.0, 600, c.text);
    ui.text(&sub, rect(r.x, r.cy() + 1.0, r.w, 17.0), 11.5, 400, if sure { c.warn } else { c.dim });
}
fn vpn(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, Island::Vpn, "ExpressVPN", "");
    let r = a.cut_top(68.0);
    ui.p.fill(r, 16.0, c.card);
    let mut r = r.inset(14.0, 0.0);
    let col = vpn_color(st);
    let b = r.cut_left(42.0).center(42.0, 42.0);
    ui.p.circle(b.cx(), b.cy(), 21.0, col.alpha(0.18));
    ui.p.icon(g::SHIELD, b, 19.0, col);
    r.cut_left(13.0);
    let words = vpn_words(st);
    if st.vpn.1.is_empty() {
        ui.text(words, r, 14.5, 600, c.text);
    } else {
        ui.text(words, rect(r.x, r.cy() - 20.0, r.w, 21.0), 14.5, 600, c.text);
        ui.text(&st.vpn.1, rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.0, 400, c.dim);
    }
    a.cut_top(6.0);
    if !st.vpn_error.is_empty() {
        ui.text(&st.vpn_error, a.cut_top(22.0).inset(4.0, 0.0), 12.0, 400, c.warn);
    }
    if st.vpn.0 == Vpn::Missing {
        return;
    }
    let b = a.cut_top(46.0).inset(0.0, 3.0).columns(2, 8.0);
    let on = st.vpn.0.wanted();
    let l = match st.vpn.0 {
        _ if st.vpn_busy.is_some() => tr("One moment…"),
        _ if on => tr("Disconnect"),
        Vpn::Unknown => tr("Start and connect"),
        _ => tr("Connect"),
    };
    ui.button(b[0], None, l, if on { Kind::Normal } else { Kind::Primary }, Act::Serve(Serve::Vpn));
    ui.button(b[1], Some(g::WINDOW), tr("Open ExpressVPN"), Kind::Normal, Act::Serve(Serve::VpnWindow));
}
fn cameras(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, Island::Cameras, tr("Cameras"), "");
    let mut f = a.cut_bottom(foot(st, Island::Cameras));
    let t = f.cut_top(50.0).inset(0.0, 3.0);
    ui.p.fill(t, 14.0, c.card);
    ui.text(tr("Keep above other windows"), t.inset(14.0, 0.0), 13.0, 400, c.text);
    let flip: Change = Rc::new(|c: &mut Config| c.services.camera_on_top ^= true);
    ui.toggle(t, 14.0, 14.0, st.cfg.services.camera_on_top, tr("Keep above other windows"), Act::Set(flip));
    ui.para(
        tr("You sign in on the page itself. Blink has no live view for browsers, only its app for phones; a page of your own that shows it works too."),
        rect(f.x + 4.0, f.y + 4.0, f.w - 8.0, 48.0),
        11.5,
        c.faint,
    );
    ui.out.body = Some((a, count(st, Island::Cameras) as f32 * ROW));
}

/// A row with something to open: a circle, two lines, and a word on the right.
fn row(ui: &mut Ui, a: &mut Rect, gl: char, col: Color, lines: (&str, &str), right: &str, act: Act) {
    let c = ui.c;
    let r = a.cut_top(ROW).inset(0.0, 3.0);
    ui.p.fill(r, 14.0, c.card);
    ui.spot(r, lines.0, 14.0, act).detail = [lines.1, right].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(", ");
    let mut r = r.inset(10.0, 0.0);
    let i = r.cut_left(34.0).center(34.0, 34.0);
    ui.p.circle(i.cx(), i.cy(), 17.0, col.alpha(0.18));
    ui.p.icon(gl, i, 15.0, col);
    r.cut_left(11.0);
    let w = ui.p.measure(right, 12.0, 400) + 2.0;
    ui.right(right, r.cut_right(w), 12.0, 400, c.dim);
    r.cut_right(8.0);
    if lines.1.is_empty() {
        ui.text(lines.0, r, 13.0, 600, c.text);
    } else {
        ui.text(lines.0, rect(r.x, r.cy() - 18.0, r.w, 19.0), 13.0, 600, c.text);
        ui.text(lines.1, rect(r.x, r.cy() + 1.0, r.w, 17.0), 11.5, 400, c.dim);
    }
}
fn people(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1000..=99_999 => format!("{:.1}k", n as f64 / 1000.0),
        _ => format!("{}k", n / 1000),
    }
}
/// How long ago, in one word or two.
fn ago(at: i64) -> String {
    let s = (smooth_platform::util::now() - at).max(0);
    if s < 60 {
        tr("now").into()
    } else if s < 86400 {
        span(s)
    } else {
        format!("{} d", s / 86400)
    }
}
pub fn body(ui: &mut Ui, i: Island) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    match i {
        Island::Cameras => {
            for (n, cam) in st.cfg.services.cameras.iter().enumerate() {
                let on = st.camera_on == Some(n);
                let (gl, col, sub) = if on { (g::STOP, c.good, tr("Open; click to close")) } else { (g::PLAY, c.accent, tr("Live view")) };
                row(ui, &mut a, gl, col, (&cam.name, sub), "", Act::Serve(Serve::Camera(n)));
            }
        }
        Island::Docker => {
            let mut last = None;
            for x in st.docker.engine.all() {
                let idle = x.life == Life::Idle;
                if last.replace(idle) != Some(idle) {
                    ui.text(if idle { tr("Idle") } else { tr("Running") }, a.cut_top(HEADING).inset(4.0, 0.0), 12.0, 600, c.dim);
                }
                container(ui, a.cut_top(ROW).inset(0.0, 3.0), x);
            }
        }
        Island::Twitch => {
            for s in &st.twitch.live {
                let Stream { login, name, title, game, viewers, .. } = s;
                let sub = [game.as_str(), title].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" · ");
                row(ui, &mut a, g::LIVE, c.bad, (name, &sub), &people(*viewers), Act::Url(format!("https://www.twitch.tv/{login}")));
            }
        }
        Island::Youtube => {
            for (name, id, title) in casts(st) {
                row(ui, &mut a, g::LIVE, c.bad, (title, name), tr("live"), Act::Url(format!("https://www.youtube.com/watch?v={id}")));
            }
            for v in latest(st) {
                let col = if v.at > st.tube_new { c.accent } else { c.dim };
                row(ui, &mut a, g::PLAY, col, (&v.title, &v.channel), &ago(v.at), Act::Url(v.url()));
            }
        }
        _ => {}
    }
}
