//! The panel of the bookmarks island: browsers, the folders in them, and the links in those.
use super::widgets::PAD;
use crate::state::*;
use crate::ui::*;
use smooth_core::bookmarks::{at, count, find, host, Mark};
use smooth_core::i18n::{plural, tr};
use smooth_core::{rect, Rect};

const W: f32 = 420.0;
const H: f32 = 560.0;
const ROW: f32 = 46.0;
/// Whoever needs more has to type more.
const MOST: usize = 60;

pub fn size(ctx: Ctx) -> (f32, f32) {
    // Always the same, so that nothing moves under the pointer on the way through the folders.
    (W, H.min(ctx.h - 90.0))
}
fn links(n: usize) -> String {
    plural(n as u64, "link", "links", ["link", "linki", "linków"])
}
/// Where one is; `None` at the list of browsers.
fn here(st: &State) -> Option<(Vec<String>, &[Mark])> {
    at(&st.marks.all, &st.marks.path)
}
fn rows(st: &State) -> usize {
    let q = st.draft(Field::Marks).trim();
    if !q.is_empty() {
        return find(&st.marks.all, q, MOST).len();
    }
    here(st).map_or(st.marks.all.len(), |h| h.1.len())
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut h = a.cut_top(30.0);
    let q = st.draft(Field::Marks).trim();
    match here(st).filter(|_| q.is_empty()) {
        Some((names, marks)) => {
            // One browser alone is where it begins, so there is nothing before it.
            if st.marks.path.len() > 1 || st.marks.all.len() > 1 {
                ui.icon_button(h.cut_left(30.0).center(30.0, 30.0), g::BACK, tr("Back"), Act::Marks(Marking::Back));
                h.cut_left(6.0);
            }
            let n = links(count(marks));
            let w = ui.p.measure(&n, 12.0, 400) + 4.0;
            ui.right(&n, h.cut_right(w), 12.0, 400, c.dim);
            h.cut_right(8.0);
            ui.text(names.last().map_or("", |n| n.as_str()), h, 15.0, 600, c.text);
        }
        None => ui.text(tr("Bookmarks"), h, 15.0, 600, c.text),
    }
    a.cut_top(8.0);
    ui.field(a.cut_top(38.0), Field::Marks, tr("Search your bookmarks"), Some(g::SEARCH), 13.5);
    a.cut_top(10.0);
    let n = rows(st);
    if n > 0 {
        ui.out.body = Some((a, n as f32 * ROW));
    } else if !q.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), q);
    } else if st.marks.ready {
        ui.empty(a, g::STAR, tr("No bookmarks on this PC"), tr("Save one in your browser and open this again"));
    }
}
pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    let q = st.draft(Field::Marks).trim();
    if !q.is_empty() {
        for f in find(&st.marks.all, q, MOST) {
            link(ui, a.cut_top(ROW), f.name, f.url, &format!("{} · {}", f.place, host(f.url)));
        }
        return;
    }
    match here(st) {
        None => {
            for (i, s) in st.marks.all.iter().enumerate() {
                folder(ui, a.cut_top(ROW), g::GLOBE, &s.name(), count(&s.marks), i);
            }
        }
        Some((_, marks)) => {
            for (i, m) in marks.iter().enumerate() {
                let r = a.cut_top(ROW);
                match m {
                    Mark::Folder { name, marks } => folder(ui, r, g::FOLDER, name, count(marks), i),
                    Mark::Link { name, url } => link(ui, r, name, url, host(url)),
                }
            }
        }
    }
}
fn folder(ui: &mut Ui, r: Rect, glyph: char, name: &str, n: usize, i: usize) {
    let c = ui.c;
    let r = r.inset(0.0, 2.0);
    ui.spot(r, name, 12.0, Act::Marks(Marking::Into(i))).detail = links(n);
    if !ui.p.sees(r) {
        return;
    }
    ui.p.fill(r, 12.0, c.card);
    let mut r = r.inset(10.0, 0.0);
    ui.p.icon(glyph, r.cut_left(26.0), 16.0, c.accent);
    r.cut_left(10.0);
    ui.p.icon(g::RIGHT, r.cut_right(16.0), 11.0, c.faint);
    r.cut_right(4.0);
    ui.right(&n.to_string(), r.cut_right(44.0), 12.0, 400, c.dim);
    r.cut_right(6.0);
    ui.text(name, r, 13.0, 600, c.text);
}
fn link(ui: &mut Ui, r: Rect, name: &str, url: &str, sub: &str) {
    let c = ui.c;
    let r = r.inset(0.0, 2.0);
    ui.spot(r, name, 12.0, Act::Url(url.into())).detail = sub.into();
    if !ui.p.sees(r) {
        return;
    }
    let mut r = r.inset(10.0, 0.0);
    letter(ui.p, &c, host(url), r.cut_left(26.0).center(26.0, 26.0));
    r.cut_left(10.0);
    ui.text(name, rect(r.x, r.cy() - 17.0, r.w, 18.0), 13.0, 400, c.text);
    ui.text(sub, rect(r.x, r.cy() + 1.0, r.w, 16.0), 11.0, 400, c.faint);
}
