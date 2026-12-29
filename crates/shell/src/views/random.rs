//! The panel of the randomizer: a wheel, dice, a coin, cards and passwords. Everything but the wheel
//! is painted anew for each moment of its movement; `Chance::secs` says which one it is.
use super::calm::chips;
use super::widgets::{title, PAD};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Painter;
use smooth_core::chance::{Reading, Way, DICE, LENGTHS, MOST, PULLS, SIDES};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::Deck;
use smooth_core::i18n::{plural, tr};
use smooth_core::{psyche, rect, Rect};
use std::f32::consts::{PI, TAU};

const W: f32 = 460.0;
const WHEEL: f32 = 290.0;
const ROW: f32 = 34.0;
const CARD: (f32, f32) = (122.0, 211.0);
/// Of a character of the password.
const CELL: (f32, f32) = (17.0, 30.0);

fn tab_name(st: &State, t: Way) -> &'static str {
    match t {
        Way::Wheel => tr("Wheel"),
        Way::Dice => tr("Dice"),
        Way::Coin => tr("Coin"),
        Way::Tarot if st.cfg.general.cards == Deck::Saints => tr("Saints"),
        Way::Tarot => tr("Tarot"),
        Way::Password => tr("Password"),
    }
}
/// What came out last, for the island on the bar. Passwords are not told.
pub fn last(st: &State) -> Option<String> {
    let c = &st.chance;
    if c.began.is_some() {
        return None;
    }
    match st.cfg.randomizer.tab {
        Way::Wheel => c.won.and_then(|w| st.cfg.randomizer.options.get(w).cloned()),
        Way::Dice => (!c.dice.is_empty()).then(|| total(&c.dice).to_string()),
        Way::Coin => c.coin.map(|h| side(h).to_string()),
        Way::Tarot | Way::Password => None,
    }
}
/// What it is set to, and what came of it. Passwords are not told here either.
pub fn now(st: &State) -> String {
    let r = &st.cfg.randomizer;
    let came = last(st);
    let what = match r.tab {
        Way::Wheel if r.options.is_empty() => String::new(),
        Way::Wheel => came.unwrap_or_else(|| plural(r.options.len() as u64, "option", "options", ["opcja", "opcje", "opcji"])),
        Way::Dice => came.map_or(format!("{}d{}", r.dice, r.sides), |t| format!("{}d{} = {t}", r.dice, r.sides)),
        Way::Coin => came.unwrap_or_default(),
        Way::Tarot => match &st.chance.cards[..] {
            [] => plural(r.cards as u64, "card", "cards", ["karta", "karty", "kart"]),
            all => all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "),
        },
        Way::Password => plural(r.password.length as u64, "character", "characters", ["znak", "znaki", "znaków"]),
    };
    [tab_name(st, r.tab), &what].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(": ")
}
fn total(d: &[u8]) -> u32 {
    d.iter().map(|x| *x as u32).sum()
}
fn side(heads: bool) -> &'static str {
    if heads {
        tr("Heads")
    } else {
        tr("Tails")
    }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let h: f32 = match st.cfg.randomizer.tab {
        Way::Wheel => 700.0,
        Way::Dice => 500.0,
        Way::Coin => 470.0,
        Way::Tarot => 590.0,
        Way::Password => 498.0,
    };
    (W, h.min(ctx.h - 90.0))
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area().inset(PAD, PAD);
    title(ui, &mut a, tr("Randomizer"), "");
    let now = st.cfg.randomizer.tab;
    let tabs = Way::ALL.into_iter().filter(|t| *t != Way::Tarot || st.cfg.general.cards != Deck::None);
    let tabs: Vec<_> = tabs.map(|t| (tab_name(st, t).to_string(), t == now, Act::Random(Random::Show(t)))).collect();
    ui.segments(a.cut_top(36.0), &tabs);
    a.cut_top(12.0);
    match now {
        Way::Wheel => wheel_tab(ui, a),
        Way::Dice => dice_tab(ui, a),
        Way::Coin => coin_tab(ui, a),
        Way::Tarot => cards_tab(ui, a),
        Way::Password => password_tab(ui, a),
    }
}
/// Quick at first, then slower.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
/// The way there and back over the top, for turning over and flying up.
fn arch(t: f32) -> f32 {
    (t.clamp(0.0, 1.0) * PI).sin()
}
/// Something that looks random, but is the same each time the moment is painted.
fn noise(seed: u32, a: usize, b: usize) -> usize {
    let mut x = seed ^ (a as u32).wrapping_mul(0x9E37_79B9) ^ (b as u32).wrapping_mul(0x85EB_CA6B);
    x = (x ^ x >> 15).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ x >> 12).wrapping_mul(0x297A_2D39);
    (x ^ x >> 15) as usize
}

// The wheel.

fn wheel_tab(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let (options, chance) = (&st.cfg.randomizer.options, &st.chance);
    // On a small screen the wheel gives way to the list.
    let d = WHEEL.min(a.h - 290.0).max(150.0);
    let mut top = a.cut_top(d + 12.0);
    top.cut_top(12.0);
    let r = top.center(d, d);
    let moving = chance.began.is_some();
    let won = chance.won.filter(|_| !moving);
    ui.out.wheel = Some(Wheel { r, names: options.clone(), won, angle: chance.to, spin: chance.began.map(|b| (b.0, b.1, chance.from)) });
    // The pointer touches the rim.
    ui.p.polygon(&[(r.cx() - 10.0, r.y - 13.0), (r.cx() + 10.0, r.y - 13.0), (r.cx(), r.y + 3.0)], c.text);
    if !options.is_empty() {
        ui.spot(r, tr("Spin the wheel"), d / 2.0, Act::Random(Random::Spin)).glow = None;
    }
    let line = a.cut_top(46.0);
    match won.and_then(|w| options.get(w)) {
        Some(w) => ui.center(w, line, 21.0, 600, c.text),
        None if moving => ui.center("…", line, 21.0, 600, c.faint),
        None if options.is_empty() => ui.center(tr("Add what to choose from"), line, 13.0, 400, c.dim),
        None => ui.center(tr("Everything on the wheel has the same chance"), line, 13.0, 400, c.dim),
    }
    let kind = if options.is_empty() || moving { Kind::Normal } else { Kind::Primary };
    let b = a.cut_top(40.0);
    ui.button(b, None, if won.is_some() { tr("Spin again") } else { tr("Spin") }, kind, Act::Random(Random::Spin));
    a.cut_top(8.0);
    let mut f = a.cut_top(38.0);
    ui.icon_button(f.cut_right(38.0).center(34.0, 34.0), g::ADD, tr("Add"), Act::Random(Random::Add));
    f.cut_right(4.0);
    ui.field(f, Field::Choice, tr("Add options, with commas between them"), None, 13.5);
    if options.is_empty() {
        return;
    }
    let mut h = a.cut_top(30.0).inset(4.0, 0.0);
    let all = tr("Remove all");
    let w = ui.p.measure(all, 12.0, 400) + 16.0;
    let b = h.cut_right(w).inset(0.0, 4.0);
    ui.center(all, b, 12.0, 400, c.dim);
    ui.spot(b, all, 11.0, Act::Random(Random::Clear));
    ui.text(&if options.len() < MOST { options.len().to_string() } else { format!("{MOST}, {}", tr("the wheel is full")) }, h, 12.0, 600, c.dim);
    ui.out.body = Some((a, options.len().div_ceil(2) as f32 * ROW));
}
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let options = &st.cfg.randomizer.options;
    let won = st.chance.won.filter(|_| st.chance.began.is_none());
    let mut a = ui.p.area();
    for (n, pair) in options.chunks(2).enumerate() {
        let cells = a.cut_top(ROW).columns(2, 6.0);
        for (i, (name, r)) in pair.iter().zip(cells).enumerate() {
            let i = n * 2 + i;
            let r = r.inset(0.0, 2.0);
            ui.p.fill(r, 10.0, if won == Some(i) { c.accent.alpha(0.28) } else { c.card });
            let mut q = r;
            let x = q.cut_right(30.0).center(26.0, 26.0);
            q.cut_left(10.0);
            ui.p.circle(q.x + 4.0, q.cy(), 4.0, colour(&c, i, options.len()));
            q.cut_left(16.0);
            ui.text(name, q, 13.0, if won == Some(i) { 600 } else { 400 }, c.text);
            ui.icon_button(x, g::CLOSE, tr("Remove"), Act::Random(Random::Remove(i))).detail = name.clone();
        }
    }
}
/// Once around the colours, beginning with that of Smooth.
fn colour(c: &Palette, i: usize, n: usize) -> Color {
    let (h, ..) = c.accent.hsl();
    // Neighbours of many are too much alike in colour alone.
    let l = if n > 6 && i % 2 == 1 { 0.36 } else { 0.46 };
    Color::from_hsl(h + 360.0 * i as f32 / n.max(1) as f32, 0.52, l)
}
/// The wheel as it stands when it was not turned. The compositor does the turning.
pub fn wheel(p: &mut Painter, c: &Palette, w: &Wheel) {
    let a = p.area();
    let (x, y, q) = (a.cx(), a.cy(), a.w / 2.0 - 2.0);
    let n = w.names.len();
    p.circle(x, y, q, if n == 0 { c.track } else { Color::WHITE.alpha(0.9) });
    let inner = q - 4.0;
    for i in 0..n {
        let (from, to) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        let col = colour(c, i, n);
        let lost = w.won.is_some_and(|x| x != i);
        p.sector(x, y, inner, from, to, if lost { col.mix(rgb(0x16181d), 0.62) } else { col });
    }
    // Lines between them, once all are there.
    for i in 0..if n > 1 { n } else { 0 } {
        let (s, k) = (i as f32 / n as f32 * TAU).sin_cos();
        let (s, k, t) = (s * inner, k * inner, 0.8 / inner);
        p.polygon(&[(x + k * t, y + s * t), (x + s + k * t, y - k + s * t), (x + s - k * t, y - k - s * t), (x - k * t, y - s * t)], Color::WHITE.alpha(0.55));
    }
    let hub = q * 0.16;
    // As large as the sector has room for where the names begin.
    let size = (TAU * inner * 0.42 / n.max(1) as f32 * 0.8).clamp(7.0, 15.0);
    let long = inner - hub - 18.0;
    for (i, name) in w.names.iter().enumerate() {
        let t = (i as f32 + 0.5) / n as f32;
        let (s, k) = (t * TAU).sin_cos();
        let mid = hub + 8.0 + long / 2.0;
        let r = rect(x + s * mid - long / 2.0, y - k * mid - 12.0, long, 24.0);
        let lost = w.won.is_some_and(|x| x != i);
        p.turned(r, t * 360.0 - 90.0, (1.0, 1.0), |p| {
            let st = Ui::style(size, 600, Color::WHITE.alpha(if lost { 0.45 } else { 1.0 }), smooth_compose::Align::Right);
            p.text(name, p.area(), st)
        });
    }
    p.circle(x, y, hub, Color::WHITE);
    p.circle(x, y, hub * 0.45, if n == 0 { c.faint } else { c.accent });
}

// Dice.

fn dice_tab(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let (cfg, ch) = (&st.cfg.randomizer, &st.chance);
    let mut foot = a.cut_bottom(42.0);
    let count = foot.cut_left(150.0);
    foot.cut_left(10.0);
    ui.button(foot, None, tr("Roll"), Kind::Primary, Act::Random(Random::Roll));
    ui.p.fill(count, 14.0, c.well);
    let mut q = count;
    let (less, more) = (q.cut_left(42.0), q.cut_right(42.0));
    ui.icon_button(less.center(36.0, 36.0), g::MINUS, tr("One die fewer"), Act::Random(Random::Dice(-1)));
    ui.icon_button(more.center(36.0, 36.0), g::ADD, tr("One die more"), Act::Random(Random::Dice(1)));
    ui.center(&format!("{}", cfg.dice), q, 16.0, 600, if cfg.dice == DICE { c.dim } else { c.text });
    a.cut_bottom(8.0);
    let mut kinds = a.cut_bottom(42.0);
    chips(ui, &mut kinds, SIDES.len(), SIDES.map(|s| (format!("{}{s}", tr("d")), s == cfg.sides, Act::Random(Random::Sides(s)))).to_vec());
    let sum = a.cut_bottom(56.0);
    let (secs, n) = (ch.secs(), cfg.dice as usize);
    if ch.began.is_some() {
        ui.center("…", sum, 24.0, 600, c.faint);
    } else if ch.dice.is_empty() {
        ui.center(tr("Choose how many dice, and how many sides they have"), sum, 13.0, 400, c.dim);
    } else {
        ui.center(&total(&ch.dice).to_string(), sum, 30.0, 600, c.text);
    }
    let columns = if n <= 4 { n } else { n.div_ceil(2) };
    let rows = n.div_ceil(columns);
    let (w, h) = (a.w / columns as f32, a.h / rows as f32);
    let d = (w * 0.76).min(h * 0.76).min(96.0);
    ui.p.clip(a);
    for i in 0..n {
        // The last row is centred when it is shorter.
        let (row, col) = (i / columns, i % columns);
        let short = (columns - (n - row * columns).min(columns)) as f32 * w / 2.0;
        let r = rect(a.x + short + col as f32 * w, a.y + row as f32 * h, w, h).center(d, d);
        let t = ((secs - i as f32 * 0.05) / 1.25).clamp(0.0, 1.0);
        let e = ease(t);
        // Falls in, bounces twice, and comes to rest.
        let up = (1.0 - t).powi(2) * (t * PI * 2.5).cos().abs();
        let way = if noise(ch.seed, i, 0).is_multiple_of(2) { 1.0 } else { -1.0 };
        let turn = (1.0 - e) * way * (420.0 + (noise(ch.seed, i, 1) % 300) as f32);
        let face = match ch.dice.get(i) {
            Some(v) if e > 0.97 => *v,
            Some(_) => (noise(ch.seed, i, 2 + (e * 16.0) as usize) % cfg.sides as usize) as u8 + 1,
            None => cfg.sides.min(6),
        };
        let faded = ch.dice.is_empty();
        ui.p.turned(r.offset((1.0 - e) * -way * 50.0, -up * (a.h * 0.8)), turn, (1.0, 1.0), |p| die(p, &c, cfg.sides, face, faded));
    }
    ui.p.unclip();
}
/// Points around the middle, the first one at the top.
fn around(a: Rect, n: usize, radius: f32) -> Vec<(f32, f32)> {
    (0..n).map(|i| (i as f32 / n as f32 * TAU).sin_cos()).map(|(s, k)| (a.cx() + s * radius, a.cy() - k * radius)).collect()
}
pub fn die(p: &mut Painter, c: &Palette, sides: u8, value: u8, faded: bool) {
    let a = p.area();
    let d = a.w;
    let (body, ink) = if faded { (c.track, c.dim) } else { (c.accent, c.on_accent) };
    if sides == 6 {
        p.fill(a, d * 0.2, body);
        let (near, mid, far) = (0.26, 0.5, 0.74);
        let pips: &[(f32, f32)] = match value {
            1 => &[(mid, mid)],
            2 => &[(near, near), (far, far)],
            3 => &[(near, near), (mid, mid), (far, far)],
            4 => &[(near, near), (far, near), (near, far), (far, far)],
            5 => &[(near, near), (far, near), (mid, mid), (near, far), (far, far)],
            _ => &[(near, near), (far, near), (near, mid), (far, mid), (near, far), (far, far)],
        };
        for (x, y) in pips {
            p.circle(x * d, y * d, d * 0.085, ink);
        }
        return;
    }
    let q = d * 0.54;
    let mut low = 0.0;
    match sides {
        4 => {
            low = d * 0.1;
            p.polygon(&around(a.offset(0.0, d * 0.08), 3, q * 1.08), body)
        }
        8 => p.polygon(&around(a, 4, q), body),
        10 => p.polygon(&[(d * 0.5, -d * 0.03), (d * 0.98, d * 0.56), (d * 0.5, d * 1.03), (d * 0.02, d * 0.56)], body),
        12 => p.polygon(&around(a, 5, q), body),
        _ => p.polygon(&around(a, 6, q), body),
    }
    p.text(&value.to_string(), a.offset(0.0, low), Ui::style(d * 0.36, 600, ink, smooth_compose::Align::Center));
}

// The coin.

fn coin_tab(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let ch = &st.chance;
    ui.button(a.cut_bottom(42.0), None, tr("Toss the coin"), Kind::Primary, Act::Random(Random::Toss));
    let line = a.cut_bottom(56.0);
    match ch.coin {
        _ if ch.began.is_some() => ui.center("…", line, 24.0, 600, c.faint),
        Some(h) => ui.center(side(h), line, 26.0, 600, c.text),
        None => ui.center(tr("Heads or tails?"), line, 13.0, 400, c.dim),
    }
    let t = (ch.secs() / (crate::chance::TOSS as f32 / 1000.0)).clamp(0.0, 1.0);
    let now = ch.coin.unwrap_or(true);
    // An odd number of half turns shows the other side.
    let halves = 12.0 + if ch.was != now { 1.0 } else { 0.0 };
    let turn = if ch.coin.is_some() && t < 1.0 { halves * PI * (1.0 - (1.0 - t).powf(1.6)) } else { halves * PI };
    let flat = turn.cos();
    let heads = if flat >= 0.0 { ch.was } else { !ch.was };
    let heads = if t < 1.0 { heads } else { now };
    let d = 150.0f32.min(a.h * 0.62);
    let ground = rect(a.x, a.bottom() - d - 14.0, a.w, d);
    let up = arch(t) * (a.h - d - 14.0).max(0.0);
    // Its shadow gets smaller the higher it is.
    let far = 1.0 - arch(t) * 0.45;
    ui.p.fill(rect(a.cx() - d * 0.36 * far, a.bottom() - 9.0, d * 0.72 * far, 7.0), 3.5, Color::BLACK.alpha(0.28 * far));
    let r = ground.center(d, d).offset(0.0, -up);
    let edge = (1.0 - flat.abs()) * 7.0 + 2.0;
    ui.p.turned(r.offset(0.0, edge), 0.0, (1.0, flat.abs().max(0.02)), |p| p.circle(d / 2.0, d / 2.0, d / 2.0, rgb(0x8a6116)));
    ui.p.turned(r, 0.0, (1.0, flat.abs().max(0.02)), |p| coin(p, heads));
    ui.spot(ground.center(d, d), tr("Toss the coin"), d / 2.0, Act::Random(Random::Toss)).glow = None;
}
fn coin(p: &mut Painter, heads: bool) {
    let a = p.area();
    let d = a.w;
    p.fill_gradient(a, d / 2.0, &[(0.0, rgb(0xf6d679)), (1.0, rgb(0xd19a2e))], false);
    p.stroke(a.inset(d * 0.07, d * 0.07), d / 2.0, d * 0.02, rgb(0xa87820));
    let ink = rgb(0x7d5813);
    if heads {
        p.icon(g::PERSON, a, d * 0.44, ink);
    } else {
        eagle(p, a.inset(d * 0.05, d * 0.05), ink);
    }
}
/// What the backs of coins show in many countries.
fn eagle(p: &Painter, a: Rect, ink: Color) {
    let k = a.w / 100.0;
    let at = |x: f32, y: f32| (a.x + x * k, a.y + y * k);
    // Only one half is described; the other is its mirror image.
    for side in [-1.0, 1.0] {
        let put = |v: &[(f32, f32)]| p.polygon(&v.iter().map(|q| at(50.0 + side * q.0, q.1)).collect::<Vec<_>>(), ink);
        // The wing, with five feathers.
        put(&[
            (3.0, 40.0),
            (9.0, 33.0),
            (17.0, 27.0),
            (27.0, 23.0),
            (36.0, 24.0),
            (32.0, 30.0),
            (37.0, 33.0),
            (31.0, 38.0),
            (34.0, 43.0),
            (27.0, 46.0),
            (28.0, 52.0),
            (21.0, 52.0),
            (20.0, 58.0),
            (14.0, 55.0),
            (9.0, 59.0),
            (3.0, 54.0),
        ]);
        // Half of the tail, and a leg.
        put(&[(0.0, 60.0), (5.0, 62.0), (12.0, 76.0), (7.0, 75.0), (5.0, 80.0), (0.0, 78.0)]);
        put(&[(5.0, 57.0), (9.0, 61.0), (15.0, 65.0), (20.0, 64.0), (18.0, 68.0), (12.0, 69.0), (6.0, 64.0)]);
    }
    p.shape(&[(50.0, 33.0), (57.0, 42.0), (57.0, 56.0), (50.0, 67.0), (43.0, 56.0), (43.0, 42.0)].map(|q| at(q.0, q.1)), ink);
    // The head looks to the side.
    p.polygon(&[(46.0, 38.0), (45.0, 26.0), (48.0, 20.0), (54.0, 19.0), (58.0, 22.0), (64.0, 26.0), (58.0, 27.0), (55.0, 30.0), (55.0, 38.0)].map(|q| at(q.0, q.1)), ink);
    p.circle(at(54.0, 23.5).0, at(54.0, 23.5).1, 1.2 * k, rgb(0xf0c968));
}

// Cards.

/// What the places of so many cards are called.
fn places(r: Reading, n: usize) -> Vec<&'static str> {
    match (r, n) {
        (Reading::Introspection, _) => [tr("1st pull"), tr("2nd pull"), tr("3rd pull")][..n].to_vec(),
        // What is, then where it goes, and only then where it came from.
        (_, 1) => vec![tr("Present")],
        (_, 2) => vec![tr("Present"), tr("Future")],
        _ => vec![tr("Past"), tr("Present"), tr("Future")],
    }
}
fn cards_tab(ui: &mut Ui, mut a: Rect) {
    let (st, r) = (ui.st, &ui.st.cfg.randomizer);
    let ch = &st.chance;
    let mut top = a.cut_top(36.0);
    let few: Vec<_> = (1..=PULLS).map(|n| (n.to_string(), n == r.cards, Act::Random(Random::Cards(n)))).collect();
    let from = ui.out.spots.len();
    ui.segments(top.cut_left(132.0), &few);
    for (s, n) in ui.out.spots[from..].iter_mut().zip(1..) {
        s.label = plural(n, "card", "cards", ["karta", "karty", "kart"]);
    }
    top.cut_left(10.0);
    let ways = [(tr("Introspection"), Reading::Introspection), (tr("Prediction"), Reading::Prediction)];
    ui.segments(top, &ways.map(|(l, w)| (l.to_string(), w == r.reading, Act::Random(Random::Reading(w)))));
    a.cut_top(12.0);
    let foot = a.cut_bottom(42.0);
    a.cut_bottom(8.0);
    let line = a.cut_bottom(26.0);
    a.cut_bottom(4.0);
    if ch.cards.is_empty() {
        canvas(ui, a);
        let ready = ch.ink.enough();
        let (label, kind) = if ready { (plural(r.cards as u64, "card", "cards", ["kartę", "karty", "kart"]), Kind::Primary) } else { (String::new(), Kind::Normal) };
        let label = if ready { format!("{} {label}", tr("Pull")) } else { tr("Draw something first").to_string() };
        ui.button(foot, None, &label, kind, Act::Random(Random::Pull));
    } else {
        pulled(ui, a);
        ui.button(foot, None, tr("Draw again"), Kind::Primary, Act::Random(Random::Wipe));
    }
    measures(ui, line);
}
/// Where the drawing is made that chooses the cards.
fn canvas(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(a, 16.0, c.well);
    ui.p.stroke(a, 16.0, 1.0, c.track);
    let ink = &st.chance.ink;
    if ink.is_empty() {
        ui.p.icon(g::BRUSH, rect(a.x, a.cy() - 46.0, a.w, 30.0), 24.0, c.faint);
        ui.center(tr("Draw or write anything here"), rect(a.x, a.cy() - 8.0, a.w, 22.0), 14.0, 600, c.dim);
        ui.center(tr("How you draw it chooses the cards"), rect(a.x, a.cy() + 14.0, a.w, 20.0), 12.5, 400, c.faint);
    }
    for s in &ink.strokes {
        let at: Vec<_> = s.iter().map(|p| (a.x + p.x, a.y + p.y)).collect();
        match at[..] {
            [(x, y)] => ui.p.circle(x, y, 1.6, c.accent),
            _ => ui.p.line(&at, 2.8, c.accent),
        }
    }
    ui.spot(a, tr("Draw with the mouse to choose the cards"), 16.0, Act::Slide(Slide::Ink)).glow = None;
}
/// What the drawing comes to, and which order of the cards that is.
fn measures(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let ch = &st.chance;
    if ch.ink.is_empty() {
        return;
    }
    if ch.cards.is_empty() {
        ui.icon_button(a.cut_right(26.0), g::DELETE, tr("Clear the canvas"), Act::Random(Random::Wipe)).tip = Some(tr("Clear the canvas").into());
    }
    let t = ch.ink.traits();
    let strokes = plural(t.lengths.len() as u64, "stroke", "strokes", ["kreska", "kreski", "kresek"]);
    let long = t.lengths.iter().sum::<u64>() / 10;
    let mut text = format!("{strokes} · {} {long} · {} × {}", tr("length"), t.width / 10, t.height / 10);
    if ch.cards.is_empty() {
        text += &format!(" · {}", plural(t.corners, "corner", "corners", ["róg", "rogi", "rogów"]));
    } else {
        text += &format!("  →  {} {} {}", grouped(ch.order.0), tr("of"), grouped(ch.order.1));
    }
    let mut style = Ui::style(12.0, 400, c.dim, smooth_compose::Align::Center);
    if ch.cards.is_empty() {
        style.align = smooth_compose::Align::Left;
        a.cut_left(4.0);
    }
    ui.p.text(&text, a, style);
}
/// `456 456`, with narrow spaces.
fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut v = String::new();
    for (i, d) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            v.push('\u{202f}');
        }
        v.push(d);
    }
    v
}
fn pulled(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let ch = &st.chance;
    let secs = ch.secs();
    let n = ch.cards.len();
    let names = places(st.cfg.randomizer.reading, n);
    // Fewer cards leave more room for what is said about them.
    let w = [280.0, 206.0, (a.w - 20.0) / 3.0][n - 1];
    let left = a.cx() - (w * n as f32 + 10.0 * (n - 1) as f32) / 2.0;
    for (i, k) in ch.cards.iter().enumerate() {
        let mut cell = rect(left + i as f32 * (w + 10.0), a.y, w, a.h);
        let at = cell.cut_top(CARD.1).center(CARD.0, CARD.1);
        // They are dealt from the right, one after another, and turned over once all lie there.
        let dealt = ease((secs - i as f32 * 0.14) / 0.5);
        let over = ((secs - 0.85 - i as f32 * 0.42) / 0.5).clamp(0.0, 1.0);
        let r = at.offset((1.0 - dealt) * (a.right() - at.x + 40.0), 0.0);
        // Asking for the picture early has it here in time.
        let picture = st.icon(&k.key);
        let half = (over * PI).cos().abs().max(0.02);
        let grow = 1.0 + arch(over) * 0.06;
        if dealt > 0.0 {
            ui.p.turned(r, (1.0 - dealt) * 24.0, (half * grow, grow), |p| match over >= 0.5 {
                true => face(p, &c, k, picture.as_deref()),
                false => back(p, &c, st.cfg.general.cards == Deck::Saints),
            });
        }
        cell.cut_top(8.0);
        ui.center(names[i], cell.cut_top(17.0), 11.5, 400, c.faint);
        let shown = ((over - 0.6) / 0.4).clamp(0.0, 1.0);
        if shown > 0.0 {
            let see = |x: Color| x.alpha(x.a * shown);
            let style = |size, weight, col| smooth_compose::TextStyle { wrap: true, ..Ui::style(size, weight, see(col), smooth_compose::Align::Center) };
            let high = ui.p.height(&k.name, 13.0, 600, cell.w).min(38.0);
            ui.p.text(&k.name, cell.cut_top(high + 3.0), style(13.0, 600, c.text));
            ui.p.text(psyche::card_meaning(&k.name).unwrap_or(""), cell.inset(2.0, 0.0), style(11.5, 400, c.dim));
        }
    }
}
fn face(p: &mut Painter, c: &Palette, k: &Card, picture: Option<&smooth_compose::Bitmap>) {
    let a = p.area();
    match picture {
        // One that lies on its side is shown whole.
        Some(b) if b.w > b.h => {
            p.fill(a, 8.0, c.track);
            p.image_fit(b, a, 1.0);
        }
        Some(b) => p.image(b, a, 8.0, 1.0),
        None => {
            p.fill(a, 8.0, c.track);
            let st = smooth_compose::TextStyle { wrap: true, ..Ui::style(13.0, 600, c.text, smooth_compose::Align::Center) };
            p.text(&k.name, a.inset(8.0, a.h * 0.4), st);
        }
    }
}
fn back(p: &mut Painter, c: &Palette, saints: bool) {
    let a = p.area();
    let (h, ..) = c.accent.hsl();
    p.fill_gradient(a, 8.0, &[(0.0, Color::from_hsl(h, 0.4, 0.34)), (1.0, Color::from_hsl(h + 30.0, 0.45, 0.2))], false);
    let gold = rgb(0xe6c67a);
    p.stroke(a.inset(6.0, 6.0), 5.0, 1.0, gold.alpha(0.7));
    p.stroke(a.inset(10.0, 10.0), 3.0, 0.6, gold.alpha(0.4));
    // A star with eight points, and a small one in each corner.
    let star = |x: f32, y: f32, q: f32| -> Vec<(f32, f32)> {
        let at = |i: usize| (i as f32 / 16.0 * TAU).sin_cos();
        (0..16)
            .map(|i| {
                (
                    at(i),
                    if i % 4 == 0 {
                        q
                    } else if i % 2 == 0 {
                        q * 0.62
                    } else {
                        q * 0.26
                    },
                )
            })
            .map(|((s, k), q)| (x + s * q, y - k * q))
            .collect()
    };
    p.arc(a.cx(), a.cy(), 38.0, 0.8, 0.0, 1.0, gold.alpha(0.5));
    if saints {
        let (x, y) = (a.cx(), a.cy());
        p.fill(rect(x - 2.5, y - 28.0, 5.0, 56.0), 1.5, gold.alpha(0.85));
        p.fill(rect(x - 17.0, y - 13.0, 34.0, 5.0), 1.5, gold.alpha(0.85));
    } else {
        p.polygon(&star(a.cx(), a.cy(), 32.0), gold.alpha(0.85));
    }
    for (x, y) in [(24.0, 26.0), (a.w - 24.0, 26.0), (24.0, a.h - 26.0), (a.w - 24.0, a.h - 26.0)] {
        p.polygon(&star(x, y, 8.0), gold.alpha(0.6));
    }
}

// Passwords.

fn password_tab(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let (r, ch) = (&st.cfg.randomizer.password, &st.chance);
    let mut b = a.cut_top(3.0 * CELL.1 + 20.0);
    ui.p.fill(b, 16.0, c.well);
    b = b.inset(8.0, 10.0);
    let all: Vec<char> = ch.password.chars().collect();
    let pool = r.pool();
    let columns = (b.w / CELL.0) as usize;
    let lines = all.len().div_ceil(columns).max(1);
    let top = b.cy() - lines as f32 * CELL.1 / 2.0;
    let t = ch.secs() / (crate::chance::MIX as f32 / 1000.0);
    for (i, real) in all.iter().enumerate() {
        let (row, col) = (i / columns, i % columns);
        let wide = (all.len() - row * columns).min(columns) as f32 * CELL.0;
        // One after another they stop changing.
        let done = t >= (i + 1) as f32 / all.len() as f32;
        let x = if done { *real } else { pool[noise(ch.seed, i, (t * 14.0) as usize) % pool.len()] };
        let colour = match x {
            _ if !done => c.faint,
            x if x.is_ascii_digit() => c.accent,
            x if x.is_ascii_alphabetic() => c.text,
            _ => c.warn,
        };
        let at = rect(b.cx() - wide / 2.0 + col as f32 * CELL.0, top + row as f32 * CELL.1, CELL.0, CELL.1);
        // A little more room than it needs, so that a wide letter is not cut short.
        ui.center(&x.to_string(), at.inset(-4.0, 0.0), 17.0, 600, colour);
    }
    a.cut_top(10.0);
    let two = a.cut_top(40.0).columns(2, 8.0);
    let (glyph, label) = if ch.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(two[0], Some(glyph), label, Kind::Primary, Act::Random(Random::Copy)).detail = tr("Password").into();
    ui.button(two[1], Some(g::RESTART), tr("Another one"), Kind::Normal, Act::Random(Random::New));
    a.cut_top(12.0);
    let mut l = a.cut_top(36.0);
    ui.text(tr("Length"), l.cut_left(70.0).inset(4.0, 0.0), 13.0, 400, c.text);
    ui.right(&r.length.to_string(), l.cut_right(32.0), 15.0, 600, c.text);
    l.cut_right(8.0);
    let v = (r.length - LENGTHS.0) as f32 / (LENGTHS.1 - LENGTHS.0) as f32;
    ui.slider(l.inset(0.0, 4.0), v, None, tr("Length"), Slide::Length);
    a.cut_top(4.0);
    for (name, on, part) in [
        (tr("Capital letters"), r.capitals, Part::Capitals),
        (tr("Digits"), r.digits, Part::Digits),
        (tr("Symbols"), r.symbols, Part::Symbols),
        (tr("Leave out look-alikes, such as 1 l I | and 0 O o"), r.clear, Part::Clear),
    ] {
        let row = a.cut_top(36.0);
        ui.text(name, rect(row.x + 4.0, row.y, row.w - 60.0, row.h), 13.0, 400, c.text);
        ui.toggle(row, 4.0, 10.0, on, name, Act::Random(Random::Flip(part)));
    }
    a.cut_top(4.0);
    let (word, col) = match r.bits() {
        0..60 => (tr("Weak"), c.bad),
        60..80 => (tr("Good"), c.warn),
        80..110 => (tr("Strong"), c.good),
        _ => (tr("Very strong"), c.good),
    };
    let mut l = a.cut_top(24.0).inset(4.0, 0.0);
    let w = ui.p.measure(word, 12.5, 600) + 10.0;
    ui.text(word, l.cut_left(w), 12.5, 600, col);
    ui.text(tr("Kept in no history, and gone once this closes"), l, 12.0, 400, c.faint);
}
