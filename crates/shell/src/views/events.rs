//! The panel of the events island: what comes round, when, and how to be told.
use super::widgets::{title, PAD};
use crate::state::*;
use crate::ui::*;
use smooth_core::due::{away, Due, Every, Unit};
use smooth_core::i18n::{long_date, month, tr};
use smooth_core::{rect, Rect};

const W: f32 = 448.0;
const ROW: f32 = 60.0;
const LINE: f32 = 40.0;
const MORE: f32 = LINE * 4.0 + 10.0;
const FOOT: f32 = 132.0;
const AHEAD: [i64; 5] = [0, 1, 3, 7, 14];

/// The next ones first, and those switched off at the end; with their places in the file.
pub fn sorted(st: &State) -> Vec<(usize, &Due)> {
    let mut v: Vec<_> = st.dues.iter().enumerate().collect();
    v.sort_by_key(|(_, d)| (!d.on, d.next(), d.minutes));
    v
}
/// What the island is about.
pub fn next(st: &State) -> Option<&Due> {
    sorted(st).first().map(|x| x.1).filter(|d| d.on)
}
pub fn when(st: &State, d: &Due) -> String {
    let left = away(d.left(st.today()));
    match d.minutes {
        Some(m) if d.left(st.today()) >= 0 => format!("{left}, {}", st.clock(m)),
        _ => left,
    }
}
fn unit_name(u: Unit) -> &'static str {
    match u {
        Unit::Day => tr("Days"),
        Unit::Week => tr("Weeks"),
        Unit::Month => tr("Months"),
        Unit::Year => tr("Years"),
    }
}

fn length(st: &State) -> f32 {
    st.dues.len() as f32 * ROW + if st.due_open.is_some() { MORE } else { 0.0 }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    (W, (PAD * 2.0 + 34.0 + length(st).max(150.0) + FOOT).min(620.0).min(ctx.h - 90.0))
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    title(ui, &mut a, tr("Events"), "");
    a.cut_top(4.0);
    let mut foot = a.cut_bottom(FOOT);
    foot.cut_top(8.0);
    let mut f = foot.cut_top(40.0);
    ui.button(f.cut_right(76.0).inset(0.0, 2.0), None, tr("Add"), Kind::Primary, Act::Submit(Field::Due));
    f.cut_right(8.0);
    ui.field(f, Field::Due, tr("Oil change, dentist 14 March 15:00…"), Some(g::ADD), 13.0);
    foot.cut_top(6.0);
    let e = st.due_new;
    let l = foot.cut_top(LINE);
    amount(ui, l, tr("Every"), e, &|e| Act::DueNew(e));
    ui.para(tr("It repeats this often, unless you write “in 3 months”, “every 6 weeks” or “once”."), rect(foot.x + 4.0, foot.y + 4.0, foot.w - 8.0, 32.0), 11.5, c.faint);
    if st.dues.is_empty() {
        ui.empty(a, g::CALENDAR, tr("Nothing comes round yet"), tr("An oil change, a check-up, a filter: it stays until you switch it off"));
        return;
    }
    let h = length(st);
    ui.out.body = Some((a, h));
}
/// `Every − 3 + [Days|Weeks|Months|Years]`.
fn amount(ui: &mut Ui, r: Rect, label: &str, e: Every, act: &dyn Fn(Every) -> Act) {
    let c = ui.c;
    let mut r = r.inset(4.0, 3.0);
    ui.text(label, r.cut_left(52.0), 12.5, 400, c.dim);
    ui.icon_button(r.cut_left(28.0).center(26.0, 28.0), g::MINUS, tr("Less"), act(Every::new(e.n - (e.n > 1) as u32, e.unit)));
    ui.center(&e.n.to_string(), r.cut_left(30.0), 13.5, 600, c.text);
    ui.icon_button(r.cut_left(28.0).center(26.0, 28.0), g::ADD, tr("More"), act(Every::new(e.n + 1, e.unit)));
    r.cut_left(10.0);
    let items: Vec<_> = Unit::ALL.iter().map(|u| (unit_name(*u).to_string(), *u == e.unit, act(Every::new(e.n, *u)))).collect();
    ui.segments(r, &items);
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let mut a = ui.p.area();
    for (i, d) in sorted(st) {
        let (left, open) = (d.left(today), st.due_open == Some(i));
        let col = match left {
            _ if !d.on => c.faint,
            ..0 => c.bad,
            0 => c.warn,
            _ => c.accent,
        };
        let r = a.cut_top(ROW).inset(0.0, 3.0);
        ui.p.fill(r, 14.0, if open { c.raised } else { c.card });
        let sub = match d.repeat {
            _ if !d.on => tr("Off, and not in the calendar").to_string(),
            Some(e) => format!("{} · {}", when(st, d), e.words()),
            None => format!("{} · {}", when(st, d), tr("once")),
        };
        let s = ui.spot(r, &d.title, 14.0, Act::Due(i, DueDo::Open));
        (s.detail, s.role) = (sub.clone(), Role::Toggle(open));
        let mut r = r.inset(8.0, 0.0);
        let day = r.cut_left(42.0).center(42.0, 42.0);
        ui.p.fill(day, 11.0, col.alpha(0.18));
        let next = d.next();
        ui.center(&next.d.to_string(), rect(day.x, day.y + 3.0, day.w, 21.0), 16.0, 600, if d.on { c.text } else { c.faint });
        let short: String = month(next.m).chars().take(3).collect();
        ui.center(&short, rect(day.x, day.y + 23.0, day.w, 14.0), 10.5, 400, col);
        r.cut_left(11.0);
        ui.icon_button(r.cut_right(26.0).center(26.0, 26.0), g::CLOSE, &format!("{}: {}", tr("Delete"), d.title), Act::Due(i, DueDo::Delete));
        r.cut_right(4.0);
        ui.toggle(r.cut_right(44.0).center(44.0, 30.0), 1.0, 12.0, d.on, &d.title, Act::Due(i, DueDo::Flip));
        r.cut_right(8.0);
        if d.on {
            let b = r.cut_right(30.0).center(30.0, 30.0);
            let now = left <= 0;
            ui.p.fill(b, 10.0, if now { col } else { c.track });
            ui.p.icon(g::CHECK, b, 13.0, if now { c.on_accent } else { c.text });
            let l = if d.repeat.is_some() { tr("Done, on to the next time") } else { tr("Done") };
            ui.spot(b, l, 10.0, Act::Due(i, DueDo::Done)).tip = Some(l.into());
            r.cut_right(8.0);
        }
        ui.text(&d.title, rect(r.x, r.cy() - 18.0, r.w, 19.0), 13.0, 600, if d.on { c.text } else { c.dim });
        ui.text(&sub, rect(r.x, r.cy() + 1.0, r.w, 17.0), 11.5, 400, if d.on && left <= 0 { col } else { c.dim });
        if open {
            more(ui, a.cut_top(MORE), i, d);
        }
    }
}
fn more(ui: &mut Ui, mut a: Rect, i: usize, d: &Due) {
    let c = ui.c;
    a.cut_top(2.0);
    let mut l = a.cut_top(LINE).inset(4.0, 3.0);
    ui.text(tr("Next"), l.cut_left(80.0), 12.5, 400, c.dim);
    ui.icon_button(l.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("A day later"), Act::Due(i, DueDo::Shift(1)));
    ui.icon_button(l.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("A day earlier"), Act::Due(i, DueDo::Shift(-1)));
    ui.text(&format!("{} {}", long_date(d.next()), d.next().y), l, 13.0, 600, c.text);

    let mut l = a.cut_top(LINE).inset(4.0, 3.0);
    ui.text(tr("Comes again"), l.cut_left(80.0), 12.5, 400, c.dim);
    let e = d.repeat.unwrap_or(Every::new(1, Unit::Month));
    ui.segments(l, &[(tr("Yes").into(), d.repeat.is_some(), Act::Due(i, DueDo::Repeat(Some(e)))), (tr("Only once").into(), d.repeat.is_none(), Act::Due(i, DueDo::Repeat(None)))]);

    let l = a.cut_top(LINE);
    match d.repeat {
        Some(e) => amount(ui, l, tr("Every"), e, &|e| Act::Due(i, DueDo::Repeat(Some(e)))),
        None => ui.text(tr("After that it is switched off."), l.inset(4.0, 0.0), 12.5, 400, c.faint),
    }

    let mut l = a.cut_top(LINE).inset(4.0, 3.0);
    ui.text(tr("Days ahead"), l.cut_left(80.0), 12.5, 400, c.dim);
    let items = AHEAD.map(|n| (n.to_string(), n == d.ahead, Act::Due(i, DueDo::Ahead(n))));
    ui.segments(l, &items);
}
