//! The bar: the islands and the pill at rest.
use super::{av, calm, events, journal, pet, services, tongue, wellness};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::agents::Phase;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Ai, Count, Detail, Island, Metric, Psyche, StatusPart, View};
use smooth_core::date::{countdown, minutes, span, Date};
use smooth_core::feeds::Sky;
use smooth_core::i18n::{plural, tr};
use smooth_core::wellness::Kind as Check;
use smooth_core::{rect, Rect};

/// Every island is this high, the pill too, or the bar would take more of the screen than it needs.
pub const H: f32 = 40.0;
pub const SLOT: f32 = 42.0;
/// The line between the open apps and the pinned ones, with the space around it.
const LINE: f32 = 11.0;
/// The arrow that shows the pinned ones.
const FOLD: f32 = 26.0;
const ICON: f32 = 26.0;
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 28.0;
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 9.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out from left to right. Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    x: f32,
    h: f32,
    /// There are only icons, so each says what it is when pointed at.
    tips: bool,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.x, 0.0, w, self.h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    fn gap(&mut self, w: f32) {
        self.x += w;
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    /// Quiet icons have the colour the user chose; those with something to tell have their own.
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        let col = if col == self.c.dim { self.c.sign() } else { col };
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
}

/// How much of an island is drawn: what the user chose, and what there is room for.
#[derive(Clone, Copy)]
struct Much {
    /// Icons, and nothing else.
    mini: bool,
    /// All details.
    full: bool,
    /// The names of things are left out.
    tight: bool,
}
impl Much {
    fn of(st: &State, ctx: Ctx, i: Island) -> Much {
        let v = st.cfg.bar.view(i);
        let room = v == View::Expanded && expanded(st).iter().position(|x| *x == i).is_some_and(|n| n < ctx.expanded);
        Much { mini: v == View::Minimal, full: room, tight: ctx.tight && !room || v == View::Minimal }
    }
}
/// The islands that are to show everything, the nearest to the pill first. The others are the first to give way.
pub fn expanded(st: &State) -> Vec<Island> {
    let order: Vec<Island> = st.cfg.bar.all().filter(|i| st.cfg.bar.in_sight(*i)).collect();
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let mut v: Vec<(usize, Island)> = order.iter().enumerate().filter(|x| st.cfg.bar.view(*x.1) == View::Expanded).map(|(n, i)| (n.abs_diff(mid), *i)).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}
/// The views that differ. Some islands have no more to say than their name.
pub fn views(i: Island) -> &'static [View] {
    match i {
        Island::Pill | Island::Apps | Island::Wallpaper => &[],
        Island::Startup | Island::Bookmarks => &[View::Minimal, View::Standard],
        _ => &[View::Minimal, View::Standard, View::Expanded],
    }
}

/// Why an island shows less than was chosen for it, if it does.
pub fn cramped(st: &State, ctx: Ctx, i: Island) -> &'static str {
    let much = Much::of(st, ctx, i);
    match st.cfg.bar.view(i) {
        _ if !st.cfg.bar.in_sight(i) => "",
        View::Expanded if !much.full => tr("No room for all details on this bar right now"),
        View::Standard if much.tight && names(i) => tr("No room for its name on this bar right now"),
        _ => "",
    }
}
/// Those that leave out words when it gets tight.
fn names(i: Island) -> bool {
    !matches!(i, Island::Status | Island::System | Island::Av | Island::Ai | Island::Github | Island::ScreenTime | Island::Container(_))
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h: H, tips: false };
    island(&mut f, st, ctx, i);
    (f.x.ceil(), H)
}
/// Two lines of text in an island: what it is about, and the rest.
fn lines(r: Rect) -> (Rect, Rect) {
    (rect(r.x, 3.0, r.w, 18.0), rect(r.x, 20.0, r.w, 16.0))
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, a) = (ui.st, ui.ctx, ui.c, ui.p.area());
    let sh = ui.p.shared();
    button(ui, i, a);
    island(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h: a.h, tips: Much::of(st, ctx, i).mini }, st, ctx, i);
}
/// All of an island is one button, if it has no parts.
fn button(ui: &mut Ui, i: Island, a: Rect) {
    let (st, ctx) = (ui.st, ui.ctx);
    let i_much = Much::of(st, ctx, i);
    if let Some(whole) = whole(st, i) {
        let s = ui.spot(a, &whole.0, a.h / 2.0, whole.1);
        s.alt = Act::Open(What::Menu(Menu::Bar));
        s.detail = detail(st, i);
        s.take = st.shot.map(|s| s.id).filter(|_| i == Island::Pill && st.pill() == Pill::Shot);
        // Without words on it, it says them when pointed at.
        s.tip = (i == Island::Ai && ai_detail(i_much) == Detail::Rings).then(|| s.detail.clone());
        if i_much.mini && i != Island::Ai && !views(i).is_empty()
            || ctx.tight && matches!(i, Island::Wellness | Island::Events | Island::Journal | Island::Startup | Island::Bookmarks | Island::Gifs | Island::Randomizer | Island::Pet)
        {
            s.tip = Some([s.label.as_str(), &s.detail].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(": "));
        }
    }
}
/// Those that may want something while nobody sees them.
pub fn may_call(i: Island) -> bool {
    matches!(i, Island::Pet | Island::Wellness)
}
fn calls(st: &State, i: Island) -> bool {
    match i {
        Island::Pet => st.pet.home.calls().is_some(),
        Island::Wellness => st.well.waiting().is_some(),
        _ => false,
    }
}
/// The name of a container, and beside it what is in it if it is open.
fn container(f: &mut Flow, st: &State, ctx: Ctx, id: u16) {
    let Some(b) = st.cfg.bar.container(id) else { return };
    let (c, who) = (f.c, Island::Container(id));
    let much = Much::of(st, ctx, who);
    let name = super::settings::name_of(&st.cfg.bar, who);
    let from = f.x;
    f.gap(5.0);
    let detail = format!("{}, {}", if b.open { tr("open") } else { tr("closed") }, b.items.len());
    chunk(f, &name, detail, Act::Box(BoxDo::Toggle(id)), &mut |f| {
        f.icon(g::LAYERS, 15.0, if b.open { c.accent } else { c.dim });
        if !much.mini {
            f.gap(7.0);
            f.text(&short(&name), 13.0, 600, c.text);
        }
        if much.full {
            f.gap(8.0);
            match b.open {
                true => f.text(&b.items.len().to_string(), 12.5, 400, c.dim),
                // What waits inside.
                false => b.items.iter().for_each(|i| sign(f, *i)),
            }
        }
        if !b.open && b.items.iter().any(|i| calls(st, *i)) {
            f.gap(6.0);
            f.add(6.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.0, c.accent));
        }
        f.gap(5.0);
        f.icon(if b.open { g::LEFT } else { g::RIGHT }, 10.0, c.accent);
    });
    let first = st.boxes.get(&id).copied().filter(|n| *n < b.items.len()).unwrap_or(0);
    let (inside, tips) = (if b.open { ctx.inside } else { 0 }, f.tips);
    let head = rect(from, 0.0, f.x - from, f.h);
    for (n, i) in b.items.iter().enumerate() {
        if n < first || n - first >= inside {
            if let Some(ui) = &mut f.ui {
                ui.out.isles.push((*i, head, false));
            }
            continue;
        }
        line(f);
        let r = rect(f.x, 0.0, size(st, f.sh, ctx, *i).0, f.h);
        if let Some(ui) = &mut f.ui {
            ui.out.isles.push((*i, r, true));
            button(ui, *i, r.inset(2.0, 4.0));
        }
        f.tips = Much::of(st, ctx, *i).mini;
        island(f, st, ctx, *i);
        f.x = r.right();
    }
    f.tips = tips;
    let hidden = b.items.len().saturating_sub(inside);
    if b.open && hidden > 0 {
        line(f);
        let next = if first + inside < b.items.len() { first + inside } else { 0 };
        chunk(f, tr("More islands"), hidden.to_string(), Act::Box(BoxDo::Page(id, next)), &mut |f| {
            f.text(&format!("+{hidden}"), 12.5, 600, c.dim);
            f.gap(3.0);
            f.icon(g::RIGHT, 10.0, c.accent);
        });
    }
    f.gap(5.0);
}
/// An island as one small picture.
fn sign(f: &mut Flow, i: Island) {
    let c = f.c;
    let glyph = match i {
        Island::Pet => return f.add(24.0, |ui, r| pet::small(ui, r.center(24.0, 24.0))),
        Island::Randomizer => return f.add(20.0, |ui, r| die(ui, r)),
        Island::System => g::CPU,
        Island::Av => g::HEADPHONES,
        Island::Wellness => g::HEART,
        Island::Events => g::CALENDAR,
        Island::Journal => g::JOURNAL,
        Island::Language => g::LANGUAGE,
        Island::Calm => g::MOON,
        Island::Bookmarks => g::STAR,
        Island::Gifs => return f.add(26.0, |ui, r| super::gifs::badge(ui, r.center(24.0, 14.0), c.sign())),
        Island::Twitch | Island::Youtube => return f.add(20.0, |ui, r| _ = services::logo(ui.p, i, r.center(17.0, 15.0))),
        Island::Ai => g::BOLT,
        Island::Github => g::CODE,
        Island::ScreenTime => g::SCREEN,
        Island::Wallpaper => g::PICTURE,
        Island::Startup => g::APPS,
        i => services::glyph(i),
    };
    f.add(20.0, |ui, r| ui.p.icon(glyph, r, 13.0, c.sign()));
}
fn die(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    ui.p.turned(r.center(14.0, 14.0), -12.0, (1.0, 1.0), |p| super::random::die(p, &Palette { accent: c.sign(), on_accent: c.solid, ..c }, 6, 5, false));
}

/// Between two islands in a container.
fn line(f: &mut Flow) {
    let c = f.c;
    f.add(5.0, |ui, r| ui.p.fill(r.center(1.5, 20.0), 0.75, c.divider()));
}

/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    match i {
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        Island::Github => format!("{} {}", contributions(st, 1), tr("today")),
        Island::Wellness => st.well.waiting().map_or(String::new(), |c| wellness::call(st, &c.kind)),
        Island::Journal => journal::sky(st),
        Island::Pet => pet::mood(st).to_string(),
        Island::Events => events::next(st).map_or(String::new(), |d| format!("{}, {}", d.title, events::when(st, d))),
        _ => String::new(),
    }
}

/// The same of a part of the system island.
fn reading(st: &State, m: Metric) -> String {
    let s = &st.stats;
    match m {
        Metric::Memory => format!("{}, {}", percent(memory(st)), bytes(s.mem_used)),
        Metric::Cpu => percent(s.cpu),
        Metric::Disk => s.disks.first().map_or(String::new(), |d| format!("{}: {} {}", d.letter, bytes(d.free), tr("free"))),
        Metric::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
    }
}
/// How much of the memory is in use.
pub fn memory(st: &State) -> f32 {
    let s = &st.stats;
    if s.mem_total > 0 {
        s.mem_used as f32 / s.mem_total as f32
    } else {
        0.0
    }
}
/// How full the first disk is.
pub fn disk(st: &State) -> f32 {
    st.stats.disks.first().filter(|d| d.total > 0).map_or(0.0, |d| 1.0 - d.free as f32 / d.total as f32)
}
pub fn metric_name(m: Metric) -> &'static str {
    match m {
        Metric::Cpu => tr("Processor"),
        Metric::Memory => tr("Memory"),
        Metric::Disk => tr("Disks"),
        Metric::Network => tr("Network"),
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => Some(match st.pill() {
            Pill::Toast | Pill::Word => {
                let t = st.toast.as_ref()?;
                (
                    format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
                    match &t.to {
                        To::Sender => Act::NoteOpen(t.note.id),
                        To::Thread(id) => Act::Agent(id.clone()),
                        To::Update => Act::Open(What::Update),
                        To::Island(i) => Act::Open(What::Widget(*i)),
                    },
                )
            }
            Pill::Agents => match st.busy_agents()[..] {
                [a] => (format!("{}: {}", a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
            },
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Media => (st.track.as_ref().map(|t| format!("{} – {}", t.title, t.artist))?, Act::Toggle(What::Home)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::Wellness => w("Wellness"),
        Island::Events => w("Events"),
        Island::Journal => w("Journal"),
        Island::Bookmarks => w("Bookmarks"),
        Island::Gifs => w("GIFs"),
        Island::Randomizer => w("Randomizer"),
        Island::Pet => Some((st.pet.home.here().map_or(tr("Pet"), |k| k.name()).to_string(), Act::Toggle(What::Widget(i)))),
        Island::Startup => Some((tr("Startup apps").to_string(), Act::Url("ms-settings:startupapps".into()))),
        Island::Status | Island::Apps | Island::System | Island::Av | Island::Calm | Island::Language | Island::Container(_) => None,
        Island::Cameras | Island::Twitch | Island::Youtube | Island::Vpn | Island::Docker => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&smooth_core::usage::Plan, smooth_core::usage::Window)> {
    let seats = smooth_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == smooth_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}/s", bytes(v as u64))
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.sign());
    });
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == smooth_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &smooth_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

fn metric(f: &mut Flow, st: &State, m: Metric, much: Much) {
    let c = f.c;
    if much.mini {
        return match m {
            Metric::Memory => gauge(f, memory(st), g::MEMORY),
            Metric::Cpu => gauge(f, st.stats.cpu, g::CPU),
            Metric::Disk => gauge(f, disk(st), g::DISK),
            Metric::Network => f.icon(net_glyph(st), 15.0, if st.stats.down + st.stats.up > 1e5 { c.accent } else { c.dim }),
        };
    }
    let name = |f: &mut Flow| {
        if much.full {
            f.text(metric_name(m), 12.5, 400, c.dim);
            f.gap(6.0);
        }
    };
    match m {
        Metric::Memory => {
            let s = &st.stats;
            let v = memory(st);
            gauge(f, v, g::MEMORY);
            f.gap(8.0);
            name(f);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(6.0);
            let total = bytes(s.mem_total);
            if much.full {
                f.sized(&format!("{} / {total}", bytes(s.mem_used)), &format!("{total} / {total}"), 12.5, 400, c.dim);
            } else {
                f.sized(&bytes(s.mem_used), &total, 12.5, 400, c.dim);
            }
        }
        Metric::Cpu => {
            let v = st.stats.cpu;
            f.icon(g::CPU, 15.0, c.dim);
            f.gap(7.0);
            name(f);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(8.0);
            // Twice as long a look back, if there is room for it.
            let n = if much.full { 60 } else { 30 };
            f.add(if much.full { 104.0 } else { 52.0 }, |ui, r| line_of(ui, r, st.cpu.iter().copied().collect(), n, load_color(&c, v)));
        }
        Metric::Disk => {
            let d = st.stats.disks.first().cloned().unwrap_or_default();
            gauge(f, disk(st), g::DISK);
            f.gap(8.0);
            name(f);
            if much.full {
                f.sized(&percent(disk(st)), "88%", 13.0, 600, c.text);
                f.gap(8.0);
            }
            f.text(&bytes(d.free), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("free"), 12.5, 400, c.dim);
            if much.full {
                f.gap(5.0);
                f.text(&format!("/ {}", bytes(d.total)), 12.5, 400, c.dim);
            }
        }
        Metric::Network => {
            name(f);
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)] {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
            if much.full {
                f.gap(9.0);
                f.add(80.0, |ui, r| {
                    let all: Vec<f32> = st.traffic.iter().map(|t| t.0 + t.1).collect();
                    let peak = all.iter().copied().fold(64.0 * 1024.0, f32::max);
                    line_of(ui, r, all.iter().map(|x| x / peak).collect(), 60, c.accent)
                });
            }
        }
    }
}

/// How something went lately: the last `n` numbers, 0–1.
fn line_of(ui: &mut Ui, r: Rect, mut h: Vec<f32>, n: usize, col: Color) {
    while h.len() < n {
        h.insert(0, 0.0);
    }
    ui.p.chart(rect(r.x, 11.0, r.w, r.h - 22.0), &h[h.len() - n..], 1.6, col, true);
}

/// Names of the user's own can be of any length.
fn short(s: &str) -> String {
    within(s, 22)
}
fn within(s: &str, most: usize) -> String {
    if s.chars().count() <= most {
        return s.into();
    }
    s.chars().take(most - 1).collect::<String>().trim_end().to_string() + "…"
}

/// A part of an island that is a button of its own.
fn chunk(f: &mut Flow, label: &str, detail: String, act: Act, draw: &mut dyn FnMut(&mut Flow)) {
    let (from, tips) = (f.x, f.tips);
    // The clickable area goes under what is drawn, so reserve it first.
    f.gap(9.0);
    draw(f);
    f.gap(9.0);
    let r = rect(from, 4.0, f.x - from, f.h - 8.0);
    if let Some(ui) = &mut f.ui {
        let s = ui.spot(r, label, 16.0, act);
        s.alt = Act::Open(What::Menu(Menu::Bar));
        s.tip = tips.then(|| [label, &detail].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(": "));
        s.detail = detail;
    }
}

/// One of the services: how it is, and what can be done about it at once.
fn service(f: &mut Flow, st: &State, much: Much, i: Island) {
    let c = f.c;
    let name = super::settings::island_name(i);
    let casts = services::casts(st).len();
    let s = &st.cfg.services;
    // What is on, what is new, and both in words.
    let (on, new, words) = match i {
        Island::Twitch => (st.twitch.live.len(), 0, st.twitch.live.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")),
        Island::Youtube => {
            let new = st.tube.unseen(&s.youtube, s.shorts);
            (casts, new, [(casts, tr("live")), (new, tr("new"))].iter().filter(|x| x.0 > 0).map(|x| format!("{} {}", x.0, x.1)).collect::<Vec<_>>().join(", "))
        }
        Island::Vpn => (0, 0, services::vpn_words(st).to_string()),
        Island::Docker => (st.docker.engine.running(), 0, services::docker_words(st)),
        _ => (0, 0, st.camera_on.and_then(|i| s.cameras.get(i)).map_or(String::new(), |c| c.name.clone())),
    };
    let col = match i {
        Island::Vpn => services::vpn_color(st),
        Island::Docker => services::docker_color(st),
        Island::Cameras if st.camera_on.is_some() => c.good,
        _ if on > 0 => c.bad,
        _ if new > 0 => c.accent,
        _ => c.dim,
    };
    chunk(f, name, words.clone(), Act::Toggle(What::Widget(i)), &mut |f| {
        if matches!(i, Island::Twitch | Island::Youtube) {
            f.add(22.0, |ui, r| {
                services::logo(ui.p, i, r.center(20.0, 17.0));
                // The logo keeps its colours; without a number next to it, a dot tells that something is on.
                if much.mini && on + new > 0 {
                    let (x, y) = (r.right() - 1.0, r.cy() - 8.0);
                    ui.p.circle(x, y, 5.0, c.solid);
                    ui.p.circle(x, y, 3.6, col);
                }
            });
        } else {
            f.icon(services::glyph(i), 15.0, col);
        }
        if much.mini {
            return;
        }
        if !much.tight {
            f.gap(7.0);
            f.text(name, 13.0, 600, c.text);
        }
        if much.full {
            f.gap(7.0);
            return f.text(&within(&services::more(st, i, &words), 52), 12.5, 400, if i == Island::Vpn { col } else { c.dim });
        }
        for (n, col) in [(on, if i == Island::Docker { col } else { c.bad }), (new, c.accent)].into_iter().filter(|x| x.0 > 0) {
            f.gap(6.0);
            f.text(&n.to_string(), 12.5, 600, col);
        }
    });
    if let Some(s) = f.ui.as_mut().and_then(|ui| ui.out.spots.last_mut()) {
        s.tip = Some([name, &words].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(": "));
    }
    match i {
        _ if much.mini => {}
        Island::Vpn if st.vpn.0 != smooth_core::services::Vpn::Missing => {
            let l = if st.vpn.0.wanted() { tr("Disconnect") } else { tr("Connect") };
            chunk(f, l, name.into(), Act::Serve(Serve::Vpn), &mut |f| f.icon(g::POWER, 14.0, if st.vpn_busy.is_some() { c.faint } else { c.text }));
        }
        Island::Cameras if !s.cameras.is_empty() => {
            let (n, on) = (st.camera_on.unwrap_or(s.camera), st.camera_on.is_some());
            let l = if on { tr("Close") } else { tr("Live view") };
            chunk(f, l, s.cameras.get(n).map_or(String::new(), |c| c.name.clone()), Act::Serve(Serve::Camera(n)), &mut |f| f.icon(if on { g::STOP } else { g::PLAY }, 13.0, c.text));
        }
        _ => {}
    }
}

/// What was done on GitHub in the last days.
fn contributions(st: &State, days: i64) -> u32 {
    let day = Date::of(st.now);
    (0..days).filter_map(|i| st.github.iter().find(|d| d.0 == day.add(-i))).map(|d| d.2).sum()
}
fn ai_detail(much: Much) -> Detail {
    match much {
        Much { mini: true, .. } => Detail::Rings,
        Much { full: true, .. } => Detail::Names,
        _ => Detail::Numbers,
    }
}
/// The time, which is copied by a click just as it stands there.
fn time(f: &mut Flow, st: &State, v: View) {
    let c = f.c;
    let now = st.time(v);
    chunk(f, tr("Copy the time"), now.clone(), Act::CopyTime(v), &mut |f| {
        if !st.cfg.general.time_format.trim().is_empty() {
            // As wide as if every digit were the widest, so that nothing moves with the seconds.
            let like: String = now.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
            return f.sized(&now, &like, 13.5, 600, c.text);
        }
        let date = st.date(v);
        if !date.is_empty() {
            f.text(&date, 13.0, 400, c.dim);
            f.gap(7.0);
        }
        f.sized(&st.clock(minutes(st.now)), &st.clock(20 * 60), 13.5, 600, c.text);
    });
    if let Some(s) = f.ui.as_mut().and_then(|ui| ui.out.spots.last_mut()) {
        s.tip = Some(tr("Copy the time").into());
    }
}
/// One part of the island with the clock.
fn status(f: &mut Flow, st: &State, much: Much, p: StatusPart) {
    let c = f.c;
    match p {
        StatusPart::Weather => {
            let Some(w) = &st.weather else { return };
            chunk(f, tr("Weather"), degrees(st, w.temp), Act::Toggle(What::Weather), &mut |f| {
                f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
                if much.mini {
                    return;
                }
                f.gap(5.0);
                f.text(&degrees(st, w.temp), 13.0, 600, c.text);
                if much.full {
                    f.gap(6.0);
                    f.text(super::widgets::sky_name(w.sky), 12.5, 400, c.dim);
                }
            });
        }
        StatusPart::Quick => {
            let net = if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name };
            let now = format!("{net}, {}", percent(st.sound.volume));
            chunk(f, tr("Quick settings"), now, Act::Toggle(What::Quick(Quick::Main)), &mut |f| {
                // The audio and video island shows who listens and looks. Without it this is the only place.
                let there = |p: Av| st.cfg.bar.has(Island::Av) && st.cfg.bar.av.contains(&p);
                if !there(Av::Input) && !st.in_use.microphone.is_empty() {
                    f.icon(g::MIC, 13.0, c.warn);
                    f.gap(7.0);
                }
                if !there(Av::Camera) && !st.in_use.camera.is_empty() {
                    f.icon(g::CAMERA, 13.0, c.good);
                    f.gap(7.0);
                }
                f.icon(g::SETTINGS, 15.0, c.text);
                if much.full {
                    f.gap(7.0);
                    f.text(&short(net), 12.5, 400, c.dim);
                }
                if let Some(b) = &st.battery {
                    f.gap(8.0);
                    f.icon(battery_glyph(b), 17.0, if b.percent <= 10 && !b.plugged { c.bad } else { c.text });
                    if !much.mini {
                        f.gap(3.0);
                        f.sized(&format!("{}%", b.percent), "88%", 12.5, 400, c.dim);
                    }
                }
            });
        }
        StatusPart::Clock => {
            time(
                f,
                st,
                if much.mini {
                    View::Minimal
                } else if much.full {
                    View::Expanded
                } else {
                    View::Standard
                },
            );
        }
    }
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    let much = Much::of(st, ctx, i);
    match i {
        Island::Pill => {
            // Words take the room of what they stand in for, so that the other islands stay where they are.
            let shows = match st.pill() {
                Pill::Word if f.ui.is_none() => st.calm_pill(),
                p => p,
            };
            pill(f, st, &shows);
            // What stays only for a moment has the pill to itself.
            if st.cfg.general.time_in_pill && !matches!(shows, Pill::Toast | Pill::Word | Pill::Shot | Pill::Code | Pill::Volume) {
                f.gap(-7.0);
                line(f);
                time(f, st, View::Minimal);
                f.gap(6.0);
            }
            return;
        }
        Island::Apps => return apps(f, st, ctx),
        Island::Container(id) => return container(f, st, ctx, id),
        Island::Status => {
            f.gap(6.0);
            for p in &st.cfg.bar.status {
                status(f, st, much, *p);
            }
            f.gap(6.0);
            return;
        }
        Island::System => {
            f.gap(5.0);
            for m in st.cfg.bar.metrics.iter().take(ctx.metrics) {
                chunk(f, metric_name(*m), reading(st, *m), Act::Toggle(What::System(*m)), &mut |f| metric(f, st, *m, much));
            }
            f.gap(5.0);
            return;
        }
        Island::Calm => {
            f.gap(5.0);
            let on = st.calm.on.is_some();
            let name = calm::name(&calm::chosen(st));
            chunk(f, tr("Meditation"), if on { name.clone() } else { String::new() }, Act::Toggle(What::Widget(i)), &mut |f| {
                f.icon(g::MOON, 15.0, if on { c.accent } else { c.dim });
                if much.mini {
                    return;
                }
                if !much.tight {
                    f.gap(7.0);
                    f.text(&if on { short(&name) } else { tr("Meditation").to_string() }, 13.0, 600, c.text);
                }
                let (left, cfg) = (calm::left(st), &st.cfg.calm);
                if much.full && !on {
                    // What the button next to it is going to play.
                    f.gap(7.0);
                    f.text(&short(&name), 12.5, 400, c.dim);
                }
                if let (true, Some(n)) = (much.full, left) {
                    f.gap(9.0);
                    f.add(60.0, |ui, r| {
                        let r = r.center(60.0, 5.0);
                        ui.p.fill(r, 2.5, c.track);
                        let gone = 1.0 - (n as f32 / cfg.minutes.max(1) as f32).clamp(0.0, 1.0);
                        ui.p.fill(rect(r.x, r.y, (r.w * gone).max(5.0), r.h), 2.5, c.accent);
                    });
                }
                if let Some(n) = left {
                    f.gap(7.0);
                    f.sized(&format!("{n} min"), "88 min", 12.5, 400, c.dim);
                } else if much.full && !on && cfg.minutes > 0 {
                    f.gap(6.0);
                    f.text(&format!("{} min", cfg.minutes), 12.5, 400, c.dim);
                }
                if much.full && on {
                    f.gap(8.0);
                    f.icon(g::VOLUME[2], 13.0, c.dim);
                    f.gap(4.0);
                    f.sized(&percent(cfg.volume), "88%", 12.5, 400, c.dim);
                }
            });
            if !much.mini {
                chunk(f, if on { tr("Stop") } else { tr("Play") }, name.clone(), Act::Calm(Calming::Toggle), &mut |f| {
                    f.icon(if on { g::STOP } else { g::PLAY }, 13.0, c.text);
                });
            }
            f.gap(5.0);
            return;
        }
        Island::Cameras | Island::Twitch | Island::Youtube | Island::Vpn | Island::Docker => {
            f.gap(5.0);
            service(f, st, much, i);
            f.gap(5.0);
            return;
        }
        Island::Language => {
            f.gap(5.0);
            let p = st.phrase();
            let text = p.map_or(tr("Learn a language"), |p| p.text);
            chunk(f, tr("Language"), text.into(), Act::Toggle(What::Widget(i)), &mut |f| {
                f.icon(g::LANGUAGE, 14.0, c.dim);
                if much.mini {
                    return;
                }
                f.gap(8.0);
                f.text(&within(text, if much.tight { 24 } else { 44 }), 13.0, 600, c.text);
                if let Some(p) = p.filter(|_| much.full) {
                    f.gap(8.0);
                    f.text(&within(p.meaning, 44), 12.5, 400, c.dim);
                } else if much.full {
                    f.gap(8.0);
                    f.text(tr("Click to choose one"), 12.5, 400, c.dim);
                }
            });
            // A look at it is enough to learn what it means.
            if let (Some(p), Some(s)) = (p, f.ui.as_mut().and_then(|ui| ui.out.spots.last_mut())) {
                s.tip = Some(if much.mini { format!("{} · {}", p.text, p.meaning) } else { p.meaning.into() });
            }
            if p.is_some() && tongue::can(st) && !much.mini {
                chunk(f, tr("Listen"), text.into(), Act::Lesson(Lesson::Say(false)), &mut |f| {
                    f.icon(g::VOLUME[2], 14.0, c.text);
                });
            }
            f.gap(5.0);
            return;
        }
        Island::Av => {
            f.gap(5.0);
            for p in av::parts(st).into_iter().filter(|p| st.cfg.bar.av.contains(p)) {
                let (label, act) = av::press(st, p);
                chunk(f, label, av::state(st, p), act, &mut |f| {
                    let shut = av::shut(st, p);
                    let col = if shut {
                        c.bad
                    } else if av::used(st, p) {
                        c.warn
                    } else {
                        c.text
                    };
                    f.add(17.0, |ui, r| {
                        ui.p.icon(av::glyph(st, p), r, 15.0, col);
                        if shut {
                            ui.p.chart(r.center(17.0, 17.0), &[1.0, 0.0], 1.8, col, false);
                        }
                    });
                    if much.full {
                        f.gap(6.0);
                        f.text(&short(&av::device(st, p)), 12.5, 400, c.dim);
                    }
                    if !much.mini {
                        f.gap(6.0);
                        f.sized(&av::state(st, p), if p == Av::Output { "88%" } else { "" }, 13.0, 600, if shut { c.bad } else { c.text });
                    }
                });
                if let Some(s) = f.ui.as_mut().and_then(|ui| ui.out.spots.last_mut()) {
                    s.tip = Some(label.into());
                }
            }
            f.gap(5.0);
            return;
        }
        _ => {}
    }
    f.gap(10.0);
    match i {
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            let detail = ai_detail(much);
            if detail == Detail::Rings && on_bar(st).next().is_some() {
                // One small thing, quiet until a limit is nearly used up. The rest is a click away.
                f.x = (f.h - 24.0) / 2.0;
                f.add(24.0, |ui, r| {
                    for (i, (_, w)) in on_bar(st).take(3).enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
                f.x += (f.h - 24.0) / 2.0;
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(7.0);
                if detail == Detail::Names {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), "88%", 13.0, 600, c.text);
                let left = w.resets_at - utc(st);
                if detail == Detail::Names && left > 0 {
                    f.gap(6.0);
                    f.text(&format!("{} {}", tr("resets in"), span(left)), 12.5, 400, c.dim);
                }
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                if !much.mini {
                    f.gap(7.0);
                    f.text(tr("AI limits"), 12.5, 400, c.dim);
                }
                if much.full {
                    f.gap(7.0);
                    f.text(tr("No accounts yet"), 12.5, 400, c.faint);
                }
            }
        }
        Island::Github => {
            let today = contributions(st, 1);
            f.icon(g::CODE, 14.0, if much.mini && today > 0 { c.accent } else { c.dim });
            if much.mini {
                f.gap(10.0);
                return;
            }
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("today"), 12.5, 400, c.dim);
            if much.full {
                f.gap(8.0);
                f.text(&contributions(st, 7).to_string(), 13.0, 600, c.text);
                f.gap(5.0);
                f.text(tr("in 7 days"), 12.5, 400, c.dim);
            }
            f.gap(9.0);
            for i in (0..if much.full { 14 } else { 7 }).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            if much.mini {
                f.icon(g::SCREEN, 15.0, c.dim);
                f.gap(10.0);
                return;
            }
            let top = st.screen.top(day, 3);
            if much.full && top.is_empty() {
                f.icon(g::SCREEN, 15.0, c.dim);
                f.gap(7.0);
                f.text(tr("Screen time"), 12.5, 400, c.dim);
            }
            for (id, secs) in top {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
                if much.full {
                    f.gap(2.0);
                    f.sized(&span(secs), "8h 88m", 12.5, 400, c.dim);
                    f.gap(7.0);
                }
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wellness => {
            if let Some(k) = st.well.waiting() {
                f.icon(wellness::glyph(&k.kind), 15.0, c.accent);
                if !much.mini {
                    f.gap(7.0);
                    f.text(&short(&wellness::call(st, &k.kind)), 13.0, 600, c.accent);
                }
                if much.full {
                    f.gap(9.0);
                }
            }
            if st.well.waiting().is_none() || much.full {
                f.icon(g::HEART, 14.0, c.dim);
            }
            if !much.mini && (st.well.waiting().is_none() || much.full) {
                f.gap(8.0);
                // A video only while there is one.
                for k in st.well.checks.iter().filter(|k| k.on && (much.full || matches!(k.kind, Check::Sit | Check::Water) || k.kind == Check::Video && k.gone > 0)) {
                    f.add(24.0, |ui, r| {
                        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, k.share(), c.accent, c.track);
                        ui.p.icon(wellness::glyph(&k.kind), r, 10.0, c.dim);
                    });
                    if much.full {
                        f.gap(5.0);
                        f.text(&short(wellness::name(&k.kind)), 12.5, 400, c.dim);
                        f.gap(5.0);
                        f.sized(&span(k.every - (k.gone - k.told).clamp(0, k.every)), "88m", 12.5, 600, c.text);
                        f.gap(4.0);
                    }
                    f.gap(7.0);
                }
                if !much.tight {
                    f.sized(&span(st.screen.total(day)), "8h 88m", 13.0, 600, c.text);
                }
            }
        }
        Island::Journal => {
            if let Some((since, _)) = st.journal.recording {
                f.icon(g::MIC, 14.0, c.bad);
                if much.mini {
                    f.gap(10.0);
                    return;
                }
                f.gap(7.0);
                if much.full {
                    f.text(tr("Voice note"), 13.0, 600, c.text);
                    f.gap(7.0);
                }
                return f.sized(&smooth_core::date::countdown(since.elapsed().as_secs() as i64), "88:88", 13.0, 600, c.bad);
            }
            let (day, cfg) = (st.today(), &st.cfg.journal);
            f.icon(g::JOURNAL, 14.0, c.dim);
            for p in st.cfg.parts().filter(|_| !much.mini) {
                let (picture, name) = match p {
                    Psyche::Sun => {
                        let sign = smooth_core::psyche::sky(day, &crate::journal::midnight).sign;
                        (journal::sign_picture(sign), journal::sign_name(sign))
                    }
                    Psyche::Moon => {
                        let phase = smooth_core::psyche::moon(day, &crate::journal::midnight).phase;
                        (journal::moon_picture(phase), journal::moon_name(phase))
                    }
                    Psyche::Word if !much.tight => {
                        f.gap(8.0);
                        let w = smooth_core::psyche::word(day);
                        f.text(w.word, 13.0, 600, c.text);
                        if much.full {
                            f.gap(6.0);
                            f.text(&within(w.meaning, 40), 12.5, 400, c.dim);
                        }
                        continue;
                    }
                    Psyche::Tarot if much.full => match &st.journal.daily {
                        Some(k) => ("", k.name.as_str()),
                        None => continue,
                    },
                    _ => continue,
                };
                f.gap(8.0);
                if !picture.is_empty() {
                    f.text(picture, 14.0, 400, c.text);
                }
                if much.full {
                    f.gap(5.0);
                    f.text(&short(name), 12.5, 400, c.dim);
                }
            }
            if !cfg.word && !much.tight {
                f.gap(8.0);
                f.text(tr("Journal"), 13.0, 600, c.text);
                if much.full {
                    f.gap(7.0);
                    f.text(tr("How was the day?"), 12.5, 400, c.dim);
                }
            }
        }
        Island::Events => {
            let next = events::next(st);
            let col = match next.map(|d| d.left(st.today())) {
                Some(..0) => c.bad,
                Some(0) => c.accent,
                _ => c.dim,
            };
            f.icon(g::CALENDAR, 14.0, col);
            if much.mini {
                f.gap(10.0);
                return;
            }
            f.gap(7.0);
            match next {
                Some(d) => {
                    if !much.tight {
                        f.text(&short(&d.title), 13.0, 600, c.text);
                        f.gap(6.0);
                    }
                    f.text(&smooth_core::due::away(d.left(st.today())), 12.5, 400, col);
                    if much.full {
                        let date = smooth_core::i18n::long_date(st.today().add(d.left(st.today())));
                        let at: Vec<String> = [date].into_iter().chain(d.minutes.map(|m| st.clock(m))).collect();
                        f.gap(8.0);
                        f.text(&at.join(", "), 12.5, 400, c.dim);
                        // And the one after it.
                        let on: Vec<_> = events::sorted(st).into_iter().map(|x| x.1).filter(|d| d.on).collect();
                        if let Some(d) = on.get(1) {
                            f.gap(12.0);
                            f.text(&short(&d.title), 12.5, 600, c.text);
                            f.gap(6.0);
                            f.text(&smooth_core::due::away(d.left(st.today())), 12.5, 400, c.dim);
                        }
                        if on.len() > 2 {
                            f.gap(8.0);
                            f.text(&format!("+{}", on.len() - 2), 12.5, 600, c.dim);
                        }
                    }
                }
                None if much.tight => {}
                None => {
                    f.text(tr("Events"), 13.0, 600, c.text);
                    if much.full {
                        f.gap(7.0);
                        f.text(tr("Nothing coming up"), 12.5, 400, c.dim);
                    }
                }
            }
        }
        Island::Bookmarks => {
            f.icon(g::STAR, 14.0, c.dim);
            if !much.tight {
                f.gap(7.0);
                f.text(tr("Bookmarks"), 13.0, 600, c.text);
            }
        }
        Island::Gifs => {
            f.add(28.0, |ui, r| super::gifs::badge(ui, r.center(27.0, 16.0), c.sign()));
            if !much.tight {
                f.gap(7.0);
                f.text(tr("Find GIFs"), 13.0, 600, c.text);
            }
            if much.full {
                f.gap(8.0);
                let words = match st.gifs.out.len() {
                    0 => format!("{} {}", tr("on"), st.cfg.gifs.source.name()),
                    n => format!("{n} {}", tr("on the screen")),
                };
                f.text(&words, 12.5, 400, c.dim);
            }
        }
        Island::Randomizer => {
            f.add(16.0, die);
            if !much.tight {
                f.gap(7.0);
                f.text(tr("Randomizer"), 13.0, 600, c.text);
            }
            if much.full {
                f.gap(8.0);
                f.text(&within(&super::random::now(st), 40), 12.5, 400, c.dim);
            }
        }
        Island::Pet => {
            f.add(30.0, |ui, r| pet::small(ui, r.center(30.0, 30.0)));
            let wants = st.pet.home.wants().is_some();
            let calls = st.pet.home.calls().is_some();
            if !much.tight {
                f.gap(6.0);
                f.text(st.pet.home.here().map_or(tr("Pet"), |k| k.name()), 13.0, 600, c.text);
            }
            if much.full {
                f.gap(8.0);
                f.text(pet::mood(st), 12.5, 400, if wants { c.accent } else { c.dim });
                f.gap(10.0);
                f.sized(&st.pet.home.coins.to_string(), "888", 12.5, 600, c.dim);
                f.gap(4.0);
                f.add(14.0, |ui, r| pet::coin(ui.p, r.cx(), r.cy(), 6.5));
            }
            // The others may want something too.
            if calls && !(wants && much.full) {
                f.gap(5.0);
                f.add(6.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.0, c.accent));
            }
        }
        Island::Startup => {
            f.icon(g::APPS, 14.0, c.dim);
            if !much.tight {
                f.gap(7.0);
                f.text(tr("Startup apps"), 13.0, 600, c.text);
            }
        }
        Island::Wallpaper => {
            f.x = 5.0;
            f.add(74.0, |ui, r| {
                let r = r.inset(0.0, 5.0);
                match &st.wallpaper {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.fill(r, r.h / 2.0, c.track),
                }
            });
            f.gap(5.0);
            return;
        }
        _ => {}
    }
    f.gap(if much.mini { 10.0 } else { 14.0 });
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    smooth_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

fn has_pins(st: &State) -> bool {
    st.pins().iter().any(|p| !st.cfg.bar.hidden_apps.contains(p))
}
/// How much room there is between the open apps and the pinned ones.
pub fn divide(st: &State) -> f32 {
    match (has_pins(st), st.tasks.iter().any(|t| !t.pinned)) {
        (false, _) => 0.0,
        (true, open) => FOLD + if open { LINE } else { 0.0 },
    }
}
fn divider(f: &mut Flow, st: &State) {
    let c = f.c;
    if divide(st) > FOLD {
        f.add(LINE, |ui, r| ui.p.fill(r.center(1.5, 20.0), 0.75, c.divider()));
    }
    let folded = st.cfg.bar.fold_pins;
    f.add(FOLD, |ui, r| {
        let l = if folded { tr("Show pinned apps") } else { tr("Hide pinned apps") };
        ui.p.icon(if folded { g::RIGHT } else { g::LEFT }, r, 11.0, c.accent);
        ui.spot(r.center(24.0, 32.0), l, 10.0, Act::FoldPins).tip = Some(l.into());
    });
}
fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    f.gap(5.0);
    f.add(SLOT, |ui, r| {
        let a = r.center(36.0, 32.0);
        ui.out.sprites.push(Sprite { key: START.into(), r: a.center(ICON, ICON), draw: Drawn::Mark, magnify: true });
        let s = ui.spot(a, tr("Start"), 11.0, Act::Toggle(What::Start));
        s.alt = Act::Open(What::Menu(Menu::Power));
        s.pic = Some(START.into());
    });
    let n = st.tasks.len().min(ctx.apps);
    let pinned = if has_pins(st) { smooth_core::tasks::only_open(&st.tasks, n) } else { usize::MAX };
    for (i, t) in st.tasks[..n].iter().enumerate() {
        if pinned == i {
            divider(f, st);
        }
        f.add(SLOT, |ui, r| {
            let name = st.app_name(&t.id);
            let on = t.windows.contains(&st.active);
            let alert = st.alert(t);
            let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows", ["okno", "okna", "okien"])) };
            if alert {
                // It calls: the whole place lights up.
                ui.p.fill(r.center(38.0, 34.0), 11.0, c.accent.alpha(0.34));
            }
            let s = ui.spot(r.center(38.0, 34.0), &format!("{name}{open}"), 11.0, Act::App(t.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            s.tip = Some(name.clone());
            s.drag = Some(t.id.clone());
            s.pic = s.drag.clone();
            let icon = rect(r.cx() - ICON / 2.0, r.cy() - ICON / 2.0 - 1.0, ICON, ICON);
            let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
            let draw = match ui.st.icon(key) {
                Some(b) => Drawn::Icon(b, 1.0),
                None => Drawn::Letter(name),
            };
            ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, magnify: true });
            if !t.windows.is_empty() {
                let w = if on {
                    16.0
                } else if t.windows.len() > 1 {
                    9.0
                } else {
                    4.0
                };
                let col = if alert || on { c.accent } else { c.faint };
                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4), draw: Drawn::Dot(col), magnify: false });
            }
        });
    }
    // None of them is in sight, but the way to them is.
    if pinned == n {
        divider(f, st);
    }
    if n < st.tasks.len() {
        f.add(SLOT, |ui, r| {
            let alert = st.tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 16.0, if alert { c.accent } else { c.sign() });
            ui.spot(r.center(36.0, 32.0), tr("More apps"), 11.0, Act::Toggle(What::Widget(Island::Apps)));
        });
    }
    f.gap(5.0);
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour).unwrap_or(st.pal.accent)
}

/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    Some(rect(SHOT_GAP, (H - SHOT_H) / 2.0, w, SHOT_H))
}

const WORD_LEFT: f32 = 35.0;
const WORD_RIGHT: f32 = 18.0;
/// How wide the pill would like to be for the words it has to say; it gets what is free on the bar.
pub fn word_width(st: &State, sh: &Shared) -> Option<f32> {
    let t = st.toast.as_ref().filter(|_| st.pill() == Pill::Word)?;
    let (title, body) = (&t.note.title, t.note.body.replace('\n', " · "));
    let w = sh.measure(title, 13.0, 600, None).0.max(sh.measure(&body, 11.5, 400, None).0);
    Some((WORD_LEFT + w.ceil() + 2.0 + WORD_RIGHT).min(420.0))
}

/// Whatever is news has the colour of the user all over it.
fn wash(f: &mut Flow) {
    let c = f.c;
    if let Some(ui) = &mut f.ui {
        let a = ui.p.area();
        ui.p.fill_gradient(a, a.h / 2.0, &[(0.0, c.accent.alpha(0.42)), (1.0, c.accent.alpha(0.16))], true);
        ui.p.stroke(a, a.h / 2.0, 1.0, c.accent.alpha(0.7));
    }
}

fn pill(f: &mut Flow, st: &State, shows: &Pill) {
    let c = f.c;
    match *shows {
        Pill::Idle => {
            f.gap(18.0);
            f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
            f.gap(9.0);
            f.text(&greeting(st), 13.5, 600, c.text);
            f.gap(20.0);
        }
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(11.0);
            f.add(26.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you", ["agent czeka na Ciebie", "agenci czekają na Ciebie", "agentów czeka na Ciebie"]),
                _ => plural(n, "agent at work", "agents at work", ["agent pracuje", "agenci pracują", "agentów pracuje"]),
            };
            let w = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(60.0, 230.0), |ui, r| {
                if n > 1 {
                    return ui.text(&title, r, 13.0, 600, if waits { c.accent } else { c.text });
                }
                let (top, below) = lines(r);
                ui.text(&title, top, 13.0, 600, c.text);
                ui.text(doing(a.phase), below, 11.5, 400, if waits { c.accent } else { c.dim });
            });
            f.gap(18.0);
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            f.gap(8.0);
            f.add(28.0, |ui, r| {
                let r = r.center(28.0, 28.0);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, 9.0, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(10.0);
            let w = f.sh.measure(&t.title, 13.0, 600, None).0.max(f.sh.measure(&t.artist, 11.5, 400, None).0).ceil() + 2.0;
            let shown = w.clamp(60.0, 210.0);
            f.add(shown, |ui, r| {
                let full = ui.p.measure(&t.title, 13.0, 600);
                let (title, artist) = if t.artist.is_empty() { (r, None) } else { (lines(r).0, Some(lines(r).1)) };
                let style = Ui::style(13.0, 600, c.text, Align::Left);
                if full > r.w && st.cfg.look.marquee && st.look.animations {
                    ui.out.marquee = Some((title, t.title.clone(), style));
                } else {
                    ui.p.text(&t.title, title, style);
                }
                if let Some(a) = artist {
                    ui.text(&t.artist, a, 11.5, 400, c.dim);
                }
            });
            f.gap(14.0);
            f.add(26.0, |ui, r| ui.out.wave = Some((r.center(26.0, 20.0), music_color(st))));
            f.gap(16.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(10.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 15.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(Toast { note: n, .. }) = &st.toast else { return };
            wash(f);
            f.gap(8.0);
            f.add(28.0, |ui, r| match smooth_core::color::Color::parse(&n.body) {
                _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(28.0, 28.0)),
                Some(picked) => ui.p.fill(r.center(26.0, 26.0), 9.0, picked),
                None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(24.0, 24.0)),
                None => ui.p.icon(g::BELL, r, 18.0, c.accent),
            });
            f.gap(10.0);
            let body = n.body.replace('\n', " · ");
            let w = f.sh.measure(&n.title, 13.0, 600, None).0.max(f.sh.measure(&body, 11.5, 400, None).0).clamp(150.0, 330.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                let (top, below) = lines(r);
                ui.text(if n.title.is_empty() { &n.app } else { &n.title }, top, 13.0, 600, c.text);
                ui.text(if body.is_empty() { &n.app } else { &body }, below, 11.5, 400, c.dim);
            });
            f.gap(6.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(6.0);
        }
        Pill::Word => {
            wash(f);
            let (Some(Toast { note: n, .. }), Some(ui)) = (&st.toast, &mut f.ui) else { return };
            let a = ui.p.area();
            // A colour that was copied is there to see.
            let dot = smooth_core::color::Color::parse(&n.body);
            ui.p.circle(22.0, a.cy(), if dot.is_some() { 6.0 } else { 3.5 }, dot.unwrap_or(c.accent));
            let r = rect(WORD_LEFT, 0.0, (a.w - WORD_LEFT - WORD_RIGHT).max(0.0), a.h);
            let body = n.body.replace('\n', " · ");
            let (title, below) = if body.is_empty() { (r, None) } else { (lines(r).0, Some(lines(r).1)) };
            let both = [Some((title, &n.title, Ui::style(13.0, 600, c.text, Align::Left))), below.map(|b| (b, &body, Ui::style(11.5, 400, c.dim, Align::Left)))];
            for (r, t, style) in both.into_iter().flatten() {
                // Only one line can move: the first that is too long.
                let long = ui.p.measure(t, style.size, style.weight) > r.w;
                if long && ui.out.marquee.is_none() && st.cfg.look.marquee && st.look.animations {
                    ui.out.marquee = Some((r, t.clone(), style));
                } else {
                    ui.p.text(t, r, style);
                }
            }
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                let (top, below) = lines(r);
                ui.text(title, top, 13.0, 600, c.text);
                ui.text(sub, below, 11.5, 400, c.dim);
            });
            f.gap(20.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 16.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(16.0);
            f.icon(volume_glyph(st), 16.0, c.text);
            f.gap(12.0);
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Next(i) => {
            let e = &st.events[i];
            let min = (e.start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&e.title, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&e.title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { format!("{} {min} min", tr("in")) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            f.gap(18.0);
        }
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&format!("{} {}", tr("Code from"), k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
}
