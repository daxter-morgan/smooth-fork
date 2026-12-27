//! The panel of the wellness island: how long one sits, watches and works, water, and checks of one's own.
use super::widgets::{title, PAD};
use crate::state::*;
use crate::ui::*;
use smooth_core::date::span;
use smooth_core::i18n::{plural, tr};
use smooth_core::rect;
use smooth_core::wellness::{Check, Kind};

const W: f32 = 476.0;
const ROW: f32 = 58.0;
const ANSWER: f32 = 44.0;
const FOOT: f32 = 48.0;

pub fn glyph(k: &Kind) -> char {
    match k {
        Kind::Sit => g::PERSON,
        Kind::Water => g::DROP,
        Kind::Video => g::VIDEO,
        Kind::Screen => g::SCREEN,
        Kind::Own(_) => g::TIMER,
    }
}
pub fn name(k: &Kind) -> &str {
    match k {
        Kind::Sit => tr("Sitting"),
        Kind::Water => tr("Water"),
        Kind::Video => tr("Video"),
        Kind::Screen => tr("Screen time"),
        Kind::Own(s) => s,
    }
}
/// What is said when it is time.
pub fn call(st: &State, k: &Kind) -> String {
    match k {
        Kind::Sit if st.well.standing => tr("Are you sitting again?").into(),
        Kind::Sit => tr("Are you still sitting?").into(),
        Kind::Water => tr("Time for some water").into(),
        Kind::Video => tr("Time to look away from the video").into(),
        Kind::Screen => tr("Time for a break from the screen").into(),
        Kind::Own(s) => s.clone(),
    }
}
/// And below that.
pub fn why(st: &State, k: &Kind) -> String {
    let gone = st.well.get(k).map_or(String::new(), |c| span(c.gone));
    match k {
        Kind::Sit => format!("{} {gone}. {}", if st.well.standing { tr("Standing for") } else { tr("Sitting for") }, tr("Click to answer")),
        Kind::Water => plural(st.well.glasses as u64, "glass today", "glasses today", ["szklanka dzisiaj", "szklanki dzisiaj", "szklanek dzisiaj"]),
        Kind::Video => format!("{} {gone}", tr("Playing for")),
        Kind::Screen => format!("{gone} {}", tr("today")),
        Kind::Own(_) => tr("Your own check").into(),
    }
}
fn status(st: &State, c: &Check) -> String {
    let w = &st.well;
    match c.kind {
        Kind::Sit => format!("{} {}", if w.standing { tr("Standing for") } else { tr("Sitting for") }, span(c.gone)),
        Kind::Water => why(st, &c.kind),
        Kind::Video if c.gone > 0 => format!("{} {} · {} {}", tr("Playing for"), span(c.gone), span(w.watched), tr("today")),
        Kind::Video => format!("{} {}", span(w.watched), tr("today")),
        Kind::Screen => format!("{} {}", span(st.screen.total(st.today())), tr("today")),
        Kind::Own(_) if !c.on => tr("Off").into(),
        Kind::Own(_) if c.waits() => tr("It is time").into(),
        Kind::Own(_) => format!("{} {}", tr("in"), span(c.every - (c.gone - c.told))),
    }
}

fn length(st: &State) -> f32 {
    st.well.checks.len() as f32 * ROW + ANSWER
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    (W, (PAD * 2.0 + 34.0 + length(st) + FOOT).min(600.0).min(ctx.h - 90.0))
}
pub fn draw(ui: &mut Ui) {
    let mut a = ui.p.area().inset(PAD, PAD);
    title(ui, &mut a, tr("Wellness"), tr("Remind me every"));
    a.cut_top(4.0);
    let mut foot = a.cut_bottom(FOOT);
    foot.cut_top(8.0);
    ui.field(foot, Field::Check, tr("Add a check: stretch every 45 min"), Some(g::ADD), 13.0);
    let h = length(ui.st);
    ui.out.body = Some((a, h));
}
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for (i, k) in st.well.checks.iter().enumerate() {
        let waits = k.waits();
        let name = name(&k.kind);
        let r = a.cut_top(ROW).inset(0.0, 3.0);
        ui.p.fill(r, 14.0, if waits { c.warn.alpha(0.16) } else { c.card });
        let mut r = r.inset(11.0, 0.0);
        let ring = r.cut_left(32.0);
        let col = if waits { c.warn } else { c.accent };
        ui.p.ring(ring.cx(), ring.cy(), 14.5, 2.6, if k.on { k.share() } else { 0.0 }, col, c.track);
        ui.p.icon(glyph(&k.kind), ring, 13.0, if waits { c.warn } else { c.dim });
        r.cut_left(11.0);
        if matches!(k.kind, Kind::Own(_)) {
            ui.icon_button(r.cut_right(26.0).center(26.0, 26.0), g::CLOSE, &format!("{}: {name}", tr("Delete")), Act::Check(i, Do::Delete));
            r.cut_right(4.0);
        }
        let s = r.cut_right(44.0);
        ui.toggle(s.center(44.0, 30.0), 1.0, 12.0, k.on, name, Act::Check(i, Do::Flip));
        r.cut_right(6.0);
        ui.icon_button(r.cut_right(24.0).center(24.0, 28.0), g::ADD, &format!("{}: {name}", tr("Less often")), Act::Check(i, Do::Step(true)));
        ui.center(&span(k.every), r.cut_right(52.0), 12.5, 600, if k.on { c.text } else { c.faint });
        ui.icon_button(r.cut_right(24.0).center(24.0, 28.0), g::MINUS, &format!("{}: {name}", tr("More often")), Act::Check(i, Do::Step(false)));
        r.cut_right(4.0);
        let answer = match k.kind {
            Kind::Sit => None,
            Kind::Water => Some(tr("I had a glass")),
            Kind::Own(_) => k.on.then_some(tr("Done")),
            _ => waits.then_some(tr("Got it")),
        };
        if let Some(l) = answer {
            let b = r.cut_right(30.0).center(30.0, 30.0);
            ui.p.fill(b, 10.0, if waits { c.warn } else { c.track });
            ui.p.icon(g::CHECK, b, 13.0, if waits { c.on_accent } else { c.text });
            ui.spot(b, l, 10.0, Act::Check(i, Do::Done)).tip = Some(l.into());
            r.cut_right(6.0);
        }
        ui.text(name, rect(r.x, r.cy() - 18.0, r.w, 19.0), 13.0, 600, if k.on { c.text } else { c.dim });
        let sub = if waits && k.kind == Kind::Sit { call(st, &k.kind) } else { status(st, k) };
        ui.text(&sub, rect(r.x, r.cy() + 1.0, r.w, 17.0), 11.5, 400, if waits { c.warn } else { c.dim });
        if k.kind == Kind::Sit {
            // Also the answer to the question.
            let up = st.well.standing;
            let l = a.cut_top(ANSWER);
            ui.segments(rect(l.x, l.y + 2.0, l.w, 34.0), &[(tr("I am sitting").into(), !up, Act::Stand(false)), (tr("I am standing").into(), up, Act::Stand(true))]);
        }
    }
}
