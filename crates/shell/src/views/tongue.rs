//! The panel of the language island: the sentence, how it sounds and what it means.
use super::calm::{chips, head};
use super::widgets::{title, PAD};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::Config;
use smooth_core::i18n::{polish, tr};
use smooth_core::{rect, tongue};
use std::rc::Rc;

const W: f32 = 470.0;
const BIG: f32 = 21.0;
const ROW: f32 = 48.0;
const EVERY: [i64; 4] = [10, 30, 60, 1440];

pub fn name(code: &str) -> &'static str {
    match code {
        "en" => tr("English"),
        "es" => tr("Spanish"),
        "fr" => tr("French"),
        "de" => tr("German"),
        "it" => tr("Italian"),
        "pt" => tr("Portuguese"),
        "pl" => tr("Polish"),
        "nl" => tr("Dutch"),
        "ja" => tr("Japanese"),
        "ko" => tr("Korean"),
        "zh" => tr("Chinese"),
        _ => "",
    }
}
/// All but the one the user speaks already.
fn others() -> Vec<&'static str> {
    let own = if polish() { "pl" } else { "en" };
    tongue::languages().into_iter().filter(|l| *l != own).collect()
}
pub fn can(st: &State) -> bool {
    smooth_platform::speak::can(&st.tongue.voices, &st.cfg.language.learn)
}
/// Heights of the sentence, how it is read and what it means.
fn lines(st: &State, sh: &Shared) -> Option<[f32; 3]> {
    let p = st.phrase()?;
    let w = W - PAD * 2.0 - 32.0;
    let of = |s: &str, size: f32| if s.is_empty() { 0.0 } else { sh.measure(s, size, 400, Some(w)).1.ceil() + 6.0 };
    Some([of(p.text, BIG), of(p.reading, 13.5), if st.cfg.language.meaning { of(p.meaning, 14.0) } else { 0.0 }])
}
fn card(st: &State, sh: &Shared) -> f32 {
    match lines(st, sh) {
        Some(l) => l.iter().sum::<f32>() + 28.0 + 50.0 + if can(st) { 0.0 } else { 38.0 },
        None => 0.0,
    }
}
fn length(st: &State) -> f32 {
    let set = if st.phrase().is_some() { 30.0 + 44.0 + 6.0 + ROW * 2.0 } else { 0.0 };
    set + 30.0 + others().len().div_ceil(4) as f32 * 42.0 + 4.0
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    (W, (PAD * 2.0 + 30.0 + card(st, sh) + 6.0 + length(st)).min(ctx.h - 90.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    title(ui, &mut a, tr("Language"), name(&st.cfg.language.learn));
    if let (Some(p), Some(h)) = (st.phrase(), lines(st, ui.p.shared())) {
        let r = a.cut_top(card(st, ui.p.shared()));
        ui.p.fill(r, 16.0, c.card);
        let mut r = r.inset(16.0, 14.0);
        ui.para(p.text, r.cut_top(h[0]), BIG, c.text);
        if h[1] > 0.0 {
            ui.para(p.reading, r.cut_top(h[1]), 13.5, c.accent);
        }
        if h[2] > 0.0 {
            ui.para(p.meaning, r.cut_top(h[2]), 14.0, c.dim);
        }
        let mut b = r.cut_bottom(38.0);
        if !can(st) {
            ui.para(tr("Windows has no voice for this language yet. It is free: Manage voices, Add voices."), rect(r.x, r.y + 2.0, r.w, 34.0), 12.0, c.warn);
        }
        ui.icon_button(b.cut_left(36.0).center(34.0, 34.0), g::LEFT, tr("The sentence before"), Act::Lesson(Lesson::Step(-1)));
        ui.icon_button(b.cut_right(36.0).center(34.0, 34.0), g::RIGHT, tr("Another sentence"), Act::Lesson(Lesson::Step(1)));
        let b = b.inset(6.0, 0.0);
        if can(st) {
            let half = b.columns(2, 8.0);
            ui.button(half[0], Some(g::VOLUME[2]), tr("Listen"), Kind::Primary, Act::Lesson(Lesson::Say(false)));
            ui.button(half[1], None, tr("Slowly"), Kind::Normal, Act::Lesson(Lesson::Say(true)));
        } else {
            ui.button(b, Some(g::DOWNLOAD), tr("Add a voice"), Kind::Primary, Act::Url("ms-settings:speech".into()));
        }
    }
    a.cut_top(6.0);
    ui.out.body = Some((a, length(st)));
}
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let cfg = &st.cfg.language;
    let mut a = ui.p.area();
    if st.phrase().is_some() {
        head(ui, &mut a, tr("A new sentence every"));
        let every = EVERY.map(|n| {
            let l = match n {
                60 => tr("Hour").to_string(),
                1440 => tr("Day").to_string(),
                n => format!("{n} min"),
            };
            (l, cfg.every == n, Act::Set(Rc::new(move |c: &mut Config| c.language.every = n)))
        });
        ui.segments(a.cut_top(44.0).inset(0.0, 4.0), &every);
        a.cut_top(6.0);
        type Flip = fn(&mut Config);
        let rows: [(&str, bool, Flip); 2] = [(tr("Show what it means"), cfg.meaning, |c| c.language.meaning ^= true), (tr("Read new ones aloud"), cfg.aloud, |c| c.language.aloud ^= true)];
        for (l, on, f) in rows {
            let r = a.cut_top(ROW).inset(0.0, 3.0);
            ui.p.fill(r, 14.0, c.card);
            ui.text(l, r.inset(14.0, 0.0), 13.0, 400, c.text);
            ui.toggle(r, 14.0, 14.0, on, l, Act::Set(Rc::new(f)));
        }
    }
    head(ui, &mut a, tr("I want to learn"));
    chips(ui, &mut a, 4, others().into_iter().map(|l| (name(l).to_string(), cfg.learn == l, Act::Lesson(Lesson::Learn(l)))).collect());
}
