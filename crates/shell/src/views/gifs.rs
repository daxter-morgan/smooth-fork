//! The panel of the GIFs island: a search, what it found, and what stands on the screen.
use super::widgets::PAD;
use crate::gifs::frame;
use crate::state::*;
use crate::ui::*;
use smooth_core::gifs::{columns, own, Kind as Sort, Source};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const W: f32 = 440.0;
const H: f32 = 620.0;
const ROW: f32 = 44.0;
const HEADING: f32 = 24.0;
const GAP: f32 = 8.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (W, H.min(ctx.h - 90.0))
}
fn sort_name(k: Sort) -> &'static str {
    match k {
        Sort::Gifs => tr("GIFs"),
        Sort::Stickers => tr("Stickers"),
        Sort::Images => tr("Pictures"),
    }
}
/// Room for those that stand on the screen.
fn standing(st: &State) -> f32 {
    match st.gifs.out.len() {
        0 => 0.0,
        n => HEADING + n as f32 * ROW + GAP,
    }
}
/// The badge that stands for the island.
pub fn badge(ui: &mut Ui, r: Rect, col: smooth_core::color::Color) {
    let k = r.h / 16.0;
    ui.p.stroke(r.inset(0.6, 0.6), 4.5 * k, 1.4 * k, col);
    ui.center("GIF", r, 8.6 * k, 700, col);
}

pub fn draw(ui: &mut Ui) {
    let (st, c, g) = (ui.st, ui.c, &ui.st.gifs);
    let (source, kind) = (st.cfg.gifs.source, st.cfg.gifs.kind());
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut h = a.cut_top(32.0);
    ui.icon_button(h.cut_right(30.0).center(30.0, 30.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Services)));
    h.cut_right(6.0);
    let all = Source::ALL.map(|s| (s.name().to_string(), s == source, Act::Gif(GifDo::Source(s))));
    ui.segments(h.cut_right(270.0), &all);
    ui.text(tr("GIFs"), h, 15.0, 600, c.text);
    a.cut_top(10.0);
    // KLIPY wants to be named here.
    let hint = match source {
        Source::Klipy => tr("Search KLIPY"),
        Source::Giphy => tr("Search GIPHY"),
        Source::Commons => tr("Search Wikimedia Commons"),
    };
    ui.field(a.cut_top(38.0), Field::Gif, hint, Some(g::SEARCH), 13.5);
    a.cut_top(8.0);
    let kinds: Vec<_> = source.kinds().iter().map(|k| (sort_name(*k).to_string(), *k == kind, Act::Gif(GifDo::Kind(*k)))).collect();
    ui.segments(a.cut_top(32.0), &kinds);
    a.cut_top(10.0);

    let mut foot = a.cut_bottom(30.0);
    a.cut_bottom(8.0);
    let (next, back) = (foot.cut_right(30.0), foot.cut_left(30.0));
    if g.more {
        ui.icon_button(next, g::RIGHT, tr("Next page"), Act::Gif(GifDo::Page(true)));
    }
    if g.page > 0 {
        ui.icon_button(back, g::LEFT, tr("Previous page"), Act::Gif(GifDo::Page(false)));
    }
    let credit = match source {
        Source::Klipy => "Powered by KLIPY",
        Source::Giphy => "Powered by GIPHY",
        Source::Commons => tr("Point at a picture to see its author and licence"),
    };
    ui.center(credit, foot, 11.5, 400, c.faint);

    let top = standing(st);
    if !g.found.is_empty() {
        let high = columns(&g.found, a.w, 3, GAP).1;
        ui.out.body = Some((a, top + high));
        return;
    }
    if top > 0.0 {
        let r = a.cut_top(top.min(a.h * 0.55));
        ui.out.body = Some((r, top));
    }
    let words = st.draft(Field::Gif).trim();
    if g.busy {
        ui.empty(a, g::SEARCH, tr("One moment…"), "");
    } else if !g.keys.open(source) && own(words).is_none() {
        let b = a.cut_bottom(a.h * 0.42).cut_top(38.0);
        ui.empty(a, g::KEY, &tr("{} needs a free key").replace("{}", source.name()), tr("Wikimedia Commons works without one"));
        ui.button(b.center(190.0, 38.0), None, tr("Add a key"), Kind::Primary, Act::Open(What::Settings(Page::Services)));
    } else if let Some(e) = &g.error {
        ui.empty(a, g::SEARCH, &tr("{} does not answer").replace("{}", source.name()), if e.is_empty() { tr("Press Enter to try again") } else { e });
    } else if words.chars().count() < 2 {
        ui.empty(a, g::SEARCH, tr("Type what you are looking for"), tr("Or paste the address of a picture, or of a file"));
    } else {
        ui.empty(a, g::SEARCH, tr("Nothing found"), words);
    }
}
pub fn body(ui: &mut Ui) {
    let (c, g) = (ui.c, &ui.st.gifs);
    let mut a = ui.p.area();
    if !g.out.is_empty() {
        ui.text(tr("On the screen"), a.cut_top(HEADING), 12.0, 600, c.dim);
        for f in &g.out {
            let r = a.cut_top(ROW).inset(0.0, 2.0);
            ui.p.fill(r, 12.0, c.card);
            let mut r = r.inset(10.0, 0.0);
            ui.icon_button(r.cut_right(28.0).center(28.0, 28.0), g::CLOSE, tr("Take it away"), Act::Gif(GifDo::Hide(f.id)));
            r.cut_right(4.0);
            let fade = format!("{}%", f.fade);
            let b = ui.button(r.cut_right(58.0).center(58.0, 28.0), None, &fade, Kind::Normal, Act::Gif(GifDo::Fade(f.id)));
            b.label = tr("How much of it is seen").into();
            b.tip = Some(b.label.clone());
            r.cut_right(6.0);
            let loose = g.moving.contains(&f.id);
            let (word, look) = if loose { (tr("Done"), Kind::Primary) } else { (tr("Move"), Kind::Normal) };
            ui.button(r.cut_right(88.0).center(88.0, 28.0), None, word, look, Act::Gif(GifDo::Move(f.id)));
            r.cut_right(8.0);
            ui.text(&f.gif.title, r, 13.0, 600, c.text);
        }
        a.cut_top(GAP);
    }
    let since = g.began.map_or(Default::default(), |t| t.elapsed());
    for (i, (x, r)) in g.found.iter().zip(columns(&g.found, a.w, 3, GAP).0).enumerate() {
        let r = r.offset(a.x, a.y);
        let name = if x.title.is_empty() { tr("Picture") } else { &x.title };
        let s = ui.spot(r, name, 10.0, Act::Gif(GifDo::Copy(i)));
        s.detail = tr("Copy").into();
        s.tip = Some([name, x.credit.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · "));
        let mut b = rect(r.right() - 62.0, r.bottom() - 32.0, 58.0, 28.0);
        let link = b.cut_right(28.0);
        let show = b.cut_left(28.0);
        for (r, tip, act) in [(show, tr("Put it on the screen"), GifDo::Show(i)), (link, tr("Copy the link"), GifDo::Link(i))] {
            let s = ui.spot(r, tip, 14.0, Act::Gif(act));
            s.detail = name.into();
            s.tip = Some(tip.into());
        }
        if !ui.p.sees(r) {
            continue;
        }
        ui.p.fill(r, 10.0, c.card);
        match g.pics.get(&x.small) {
            Some(film) => match frame(film, since) {
                Some(b) => ui.p.image(b, r, 10.0, if g.getting == Some(i) { 0.35 } else { 1.0 }),
                None => ui.p.icon(g::PICTURE, r, 18.0, c.faint),
            },
            None => ui.center("…", r, 18.0, 600, c.faint),
        }
        if g.getting == Some(i) {
            ui.center(tr("One moment…"), r, 12.0, 600, c.text);
        }
        // Always readable, whatever is behind them.
        for (r, sign) in [(show, g::SCREEN), (link, g::LINK)] {
            ui.p.fill(r, 14.0, smooth_core::color::Color::BLACK.alpha(0.55));
            ui.p.icon(sign, r, 13.0, smooth_core::color::rgb(0xffffff));
        }
    }
}
