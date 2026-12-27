//! The panel of the meditation island: what plays, how loud, for how long, and what else there is.
use super::widgets::{title, PAD};
use crate::state::*;
use crate::ui::*;
use smooth_core::calm::{Sound, TONES};
use smooth_core::i18n::{plural, tr};
use smooth_core::{rect, Rect};
use std::time::Instant;

const W: f32 = 470.0;
const HEAD: f32 = 30.0;
const CHIP: f32 = 42.0;
const FOOT: f32 = 48.0;
const TIMES: [i64; 6] = [5, 10, 20, 30, 60, 0];

pub fn name(s: &Sound) -> String {
    match s {
        Sound::Tone(hz) => format!("{hz} Hz"),
        Sound::White => tr("White noise").into(),
        Sound::Pink => tr("Pink noise").into(),
        Sound::Brown => tr("Brown noise").into(),
        Sound::Ocean => tr("Ocean waves").into(),
        Sound::Rain => tr("Rain").into(),
        Sound::File(f) => f.rsplit_once('.').map_or(f.as_str(), |x| x.0).into(),
    }
}
/// What plays, or would if one pressed the button.
pub fn chosen(st: &State) -> Sound {
    st.calm.on.clone().or_else(|| Sound::parse(&st.cfg.calm.sound)).unwrap_or(Sound::Ocean)
}
/// Minutes until it ends, the one that has begun included.
pub fn left(st: &State) -> Option<u64> {
    st.calm.until.map(|t| t.saturating_duration_since(Instant::now()).as_secs().div_ceil(60))
}
fn minutes(n: u64) -> String {
    plural(n, "minute", "minutes", ["minuta", "minuty", "minut"])
}
fn status(st: &State) -> String {
    match (&st.calm.on, left(st)) {
        _ if st.calm.failed => tr("This one cannot be played").into(),
        (None, _) => tr("Sit comfortably and press play").into(),
        (_, Some(n)) => format!("{} {} {}", tr("Fades out"), tr("in"), minutes(n)),
        _ => tr("Plays until you stop it").into(),
    }
}
/// Rows of buttons that belong together.
fn rows(n: usize, columns: usize) -> f32 {
    n.div_ceil(columns) as f32 * CHIP
}
fn length(st: &State) -> f32 {
    let own = if st.calm.files.is_empty() { 44.0 } else { rows(st.calm.files.len(), 2) };
    HEAD * 3.0 + rows(Sound::NOISES.len(), 3) + rows(TONES.len(), 4) + own + 6.0
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    (W, (PAD * 2.0 + 34.0 + 72.0 + 46.0 + 48.0 + length(st) + FOOT).min(680.0).min(ctx.h - 90.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    title(ui, &mut a, tr("Meditation"), "");
    let r = a.cut_top(66.0);
    ui.p.fill(r, 16.0, c.card);
    let on = st.calm.on.is_some();
    let mut r = r.inset(13.0, 0.0);
    let b = r.cut_left(42.0).center(42.0, 42.0);
    ui.p.circle(b.cx(), b.cy(), 21.0, c.accent);
    ui.p.icon(if on { g::STOP } else { g::PLAY }, b, 16.0, c.on_accent);
    ui.spot(b, if on { tr("Stop") } else { tr("Play") }, 21.0, Act::Calm(Calming::Toggle));
    r.cut_left(13.0);
    ui.text(&name(&chosen(st)), rect(r.x, r.cy() - 20.0, r.w, 21.0), 14.5, 600, c.text);
    ui.text(&status(st), rect(r.x, r.cy() + 1.0, r.w, 18.0), 12.0, 400, if st.calm.failed { c.warn } else { c.dim });
    a.cut_top(6.0);
    ui.slider(a.cut_top(40.0).inset(0.0, 2.0), st.cfg.calm.volume, Some(g::VOLUME[2]), tr("Volume"), Slide::Calm);
    a.cut_top(6.0);
    let mut l = a.cut_top(42.0).inset(0.0, 4.0);
    ui.text(tr("Minutes"), l.cut_left(66.0).inset(4.0, 0.0), 12.5, 400, c.dim);
    let times = TIMES.map(|n| (if n == 0 { "∞".to_string() } else { n.to_string() }, st.cfg.calm.minutes == n, Act::Calm(Calming::Minutes(n))));
    ui.segments(l, &times);
    let mut foot = a.cut_bottom(FOOT);
    foot.cut_top(10.0);
    ui.button(foot, Some(g::FOLDER), tr("Add sounds of your own"), Kind::Normal, Act::Calm(Calming::Folder));
    ui.out.body = Some((a, length(st)));
}
/// A choice among several, as a button of its own.
pub fn chip(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    let r = r.inset(3.0, 3.0);
    ui.p.fill(r, 12.0, if on { c.accent } else { c.card });
    ui.center(label, r.inset(8.0, 0.0), 12.5, if on { 600 } else { 400 }, if on { c.on_accent } else { c.text });
    ui.spot(r, label, 12.0, act).role = Role::Radio(on);
}
pub fn chips(ui: &mut Ui, a: &mut Rect, columns: usize, all: Vec<(String, bool, Act)>) {
    for line in all.chunks(columns) {
        let mut r = a.cut_top(CHIP).inset(-3.0, 0.0);
        let w = r.w / columns as f32;
        for (l, on, act) in line {
            chip(ui, r.cut_left(w), l, *on, act.clone());
        }
    }
}
pub fn head(ui: &mut Ui, a: &mut Rect, s: &str) {
    let r = a.cut_top(HEAD);
    ui.text(s, rect(r.x + 4.0, r.y + 6.0, r.w - 8.0, r.h - 6.0), 12.5, 600, ui.c.dim);
}
pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    let now = chosen(st);
    let to = |s: Sound| (name(&s), s == now, Act::Calm(Calming::Play(s)));
    head(ui, &mut a, tr("Noises and nature"));
    chips(ui, &mut a, 3, Sound::NOISES.into_iter().map(to).collect());
    head(ui, &mut a, tr("Tones"));
    chips(ui, &mut a, 4, TONES.into_iter().map(|t| to(Sound::Tone(t))).collect());
    head(ui, &mut a, tr("Your sounds"));
    if st.calm.files.is_empty() {
        ui.para(tr("Put whale songs, bells or anything else into the folder, as MP3, WAV, FLAC or M4A. Then open this panel again."), rect(a.x + 4.0, a.y + 2.0, a.w - 8.0, 40.0), 12.0, ui.c.faint);
    } else {
        chips(ui, &mut a, 2, st.calm.files.iter().map(|f| to(Sound::File(f.clone()))).collect());
    }
}
