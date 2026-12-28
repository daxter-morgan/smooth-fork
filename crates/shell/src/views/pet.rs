//! The pet and its panel. All four are drawn from round shapes in a square of 100 by 100, so they are as sharp on the
//! bar as in the panel, and every part of them can move. Which moment is painted depends on the clock alone.
use super::widgets::{title, PAD};
use crate::pet::{EATING, LIVELY, POP};
use crate::state::*;
use crate::ui::{Kind as Look, *};
use smooth_compose::Painter;
use smooth_core::color::{rgb, Color};
use smooth_core::i18n::tr;
use smooth_core::pet::{Game, Kind, Need, DISHES, EFFORT, LOW, PRIZE, ROUNDS, SLACK, STAY, TREAT};
use smooth_core::{rect, Rect};
use smooth_platform::util;
use std::f32::consts::{PI, TAU};

const W: f32 = 440.0;
const SCENE: f32 = 224.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (W, (PAD * 2.0 + 34.0 + 46.0 + SCENE + 10.0 + 50.0 + 76.0 + 46.0).min(ctx.h - 90.0))
}
pub fn need_name(n: Need) -> &'static str {
    match n {
        Need::Food => tr("Food"),
        Need::Fun => tr("Fun"),
        Need::Love => tr("Love"),
    }
}
/// How it is, in a word.
pub fn mood(st: &State) -> &'static str {
    match st.pet.home.wants() {
        _ if st.pet.home.here().is_none() => tr("Choose a pet"),
        Some(Need::Food) => tr("hungry"),
        Some(Need::Fun) => tr("bored"),
        Some(Need::Love) => tr("lonely"),
        None if st.pet.home.content() => tr("happy"),
        None => tr("fine"),
    }
}
fn dish(k: Kind, i: usize) -> &'static str {
    match (k, i) {
        (Kind::Dog, 0) => tr("Kibble"),
        (Kind::Dog, 1) => tr("Bone"),
        (Kind::Dog, _) => tr("Steak"),
        (Kind::Cat, 0) => tr("Milk"),
        (Kind::Cat, 1) => tr("Fish"),
        (Kind::Cat, _) => tr("Shrimp"),
        (Kind::Bird, 0) => tr("Seeds"),
        (Kind::Bird, 1) => tr("Berries"),
        (Kind::Bird, _) => tr("Melon"),
        (Kind::Pony, 0) => tr("Gummies"),
        (Kind::Pony, 1) => tr("Doomscroll"),
        (Kind::Pony, _) => tr("Weed pen"),
    }
}
fn game_name(k: Kind) -> &'static str {
    match k {
        Kind::Dog => tr("Catch the ball"),
        Kind::Cat => tr("Hunt the red dot"),
        Kind::Bird => tr("Sing along"),
        Kind::Pony => tr("Jump the fences"),
    }
}

// The pen.

/// Paints in the square of the pet, wherever that is and however it is turned.
#[derive(Clone, Copy)]
struct Pen<'a, 'p> {
    p: &'a Painter<'p>,
    m: [f32; 6],
    /// Everything in this one colour: a shadow.
    flat: Option<Color>,
}
impl<'a, 'p> Pen<'a, 'p> {
    /// The square begins at `x`, `y` and is `d` wide.
    fn new(p: &'a Painter<'p>, x: f32, y: f32, d: f32) -> Self {
        Pen { p, m: [d / 100.0, 0.0, 0.0, d / 100.0, x, y], flat: None }
    }
    fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let m = self.m;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }
    fn with(self, n: [f32; 6]) -> Self {
        let m = self.m;
        let (x, y) = self.at((n[4], n[5]));
        Pen { m: [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3], x, y], ..self }
    }
    fn shift(self, x: f32, y: f32) -> Self {
        self.with([1.0, 0.0, 0.0, 1.0, x, y])
    }
    /// Clockwise around a point.
    fn turn(self, degrees: f32, x: f32, y: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        self.with([c, s, -s, c, x - c * x + s * y, y - s * x - c * y])
    }
    /// Larger or smaller, seen from a point.
    fn grow(self, w: f32, h: f32, x: f32, y: f32) -> Self {
        self.with([w, 0.0, 0.0, h, x - w * x, y - h * y])
    }
    fn thick(&self, w: f32) -> f32 {
        let m = self.m;
        w * (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
    }
    fn shape(&self, points: &[(f32, f32)], col: Color) {
        self.p.shape(&points.iter().map(|q| self.at(*q)).collect::<Vec<_>>(), self.flat.unwrap_or(col))
    }
    fn poly(&self, points: &[(f32, f32)], col: Color) {
        self.p.polygon(&points.iter().map(|q| self.at(*q)).collect::<Vec<_>>(), self.flat.unwrap_or(col))
    }
    fn line(&self, points: &[(f32, f32)], w: f32, col: Color) {
        self.p.line(&points.iter().map(|q| self.at(*q)).collect::<Vec<_>>(), self.thick(w), self.flat.unwrap_or(col))
    }
    fn dot(&self, x: f32, y: f32, r: f32, col: Color) {
        let (x, y) = self.at((x, y));
        self.p.circle(x, y, self.thick(r), self.flat.unwrap_or(col))
    }
    fn oval(&self, x: f32, y: f32, (w, h): (f32, f32), degrees: f32, col: Color) {
        let (s, c) = degrees.to_radians().sin_cos();
        let on = |i: usize| {
            let (b, a) = (i as f32 / 12.0 * TAU).sin_cos();
            (x + a * w * c - b * h * s, y + a * w * s + b * h * c)
        };
        self.shape(&std::array::from_fn::<_, 12, _>(on), col)
    }
}

// The faces.

/// What a pet does at one moment.
#[derive(Clone, Copy, Debug, Default)]
struct Pose {
    /// Seconds on its own clock.
    t: f32,
    /// How far the eyes are closed, and whether it smiles with them.
    blink: f32,
    joy: bool,
    sad: bool,
    /// How far the mouth is open.
    mouth: f32,
    /// Of the head, in degrees.
    tilt: f32,
    /// How far ears, wings and the tail swing.
    swing: f32,
    /// Legs in motion.
    walk: f32,
    /// Red eyes, half closed.
    red: bool,
}
const INK: Color = rgb(0x2a2430);
/// The coat of the pony, and lines that can be seen on it.
const BLACK: Color = rgb(0x1e1e26);
const PALE: Color = rgb(0xcfcbe0);

fn eyes(q: Pen, y: f32, apart: f32, r: f32, iris: Option<Color>, ink: Color, s: &Pose) {
    for side in [-1.0, 1.0] {
        let x = 50.0 + side * apart;
        if s.joy {
            q.line(&[(x - r, y + r * 0.45), (x, y - r * 0.55), (x + r, y + r * 0.45)], r * 0.42, ink);
        } else if s.blink > 0.75 {
            q.line(&[(x - r, y), (x, y + r * 0.3), (x + r, y)], r * 0.4, ink);
        } else {
            let e = q.grow(1.0, 1.0 - s.blink * 0.85, x, y);
            if let Some(c) = iris {
                e.oval(x, y, (r * 1.12, r * 1.12), 0.0, c);
                e.oval(x, y, (r * 0.62, r * 0.98), 0.0, INK);
            } else {
                e.oval(x, y, (r * 0.92, r * 1.08), 0.0, INK);
            }
            e.dot(x + r * 0.3, y - r * 0.4, r * 0.32, Color::WHITE);
        }
        if s.sad && !s.joy {
            q.line(&[(x - side * r * 1.1, y - r * 2.1), (x + side * r * 1.1, y - r * 1.35)], r * 0.32, ink.alpha(0.8));
        }
    }
}
/// The corners of the mouth, and what is behind it when it opens.
fn mouth(q: Pen, y: f32, w: f32, ink: Color, s: &Pose, tongue: bool) {
    if s.mouth > 0.08 {
        let h = w * 0.95 * s.mouth;
        q.shape(&[(50.0 - w * 0.7, y), (50.0, y + 1.0), (50.0 + w * 0.7, y), (50.0 + w * 0.45, y + h), (50.0, y + h * 1.25), (50.0 - w * 0.45, y + h)], rgb(0x7a2c3a));
        if tongue {
            q.oval(50.0, y + h * 0.95, (w * 0.36, h * 0.42), 0.0, rgb(0xf08a98));
        }
    }
    let d = if s.sad { -1.0 } else { 1.0 };
    q.line(&[(50.0 - w, y - d), (50.0 - w * 0.5, y + 2.4 * d), (50.0, y), (50.0 + w * 0.5, y + 2.4 * d), (50.0 + w, y - d)], 2.2, ink);
}
/// The head alone, seen from the front. It fills the square.
fn face(q: Pen, k: Kind, s: &Pose) {
    let q = q.turn(s.tilt, 50.0, 60.0);
    let sway = (s.t * 9.0).sin() * s.swing;
    match k {
        // A Chihuahua: all ears and eyes.
        Kind::Dog => {
            let (fur, dark, cream) = (rgb(0xcf9a63), rgb(0xa8733f), rgb(0xfaead2));
            for side in [-1.0, 1.0f32] {
                let x = |x: f32| 50.0 + side * x;
                let e = q.turn(side * (sway * 5.0 + if s.sad { 16.0 } else { 0.0 }), x(24.0), 34.0);
                e.shape(&[(x(7.0), 29.0), (x(15.0), 13.0), (x(33.0), 2.0), (x(43.0), 5.0), (x(43.0), 24.0), (x(29.0), 45.0)], fur.mix(dark, 0.35));
                e.shape(&[(x(14.0), 28.0), (x(20.0), 16.0), (x(33.0), 8.0), (x(38.5), 10.0), (x(38.0), 23.0), (x(28.0), 38.0)], rgb(0xf0b7aa));
            }
            q.shape(&[(50.0, 20.0), (69.0, 23.0), (80.0, 40.0), (75.0, 56.0), (61.0, 69.0), (50.0, 72.0), (39.0, 69.0), (25.0, 56.0), (20.0, 40.0), (31.0, 23.0)], fur);
            q.shape(&[(50.0, 22.0), (55.0, 34.0), (54.0, 54.0), (46.0, 54.0), (45.0, 34.0)], cream);
            q.oval(50.0, 63.0, (14.0, 10.0), 0.0, cream);
            for side in [-1.0, 1.0f32] {
                q.oval(50.0 + side * 14.0, 32.0, (3.8, 2.6), side * 18.0, cream);
            }
            eyes(q, 45.5, 16.0, 7.6, None, INK, s);
            mouth(q, 64.0, 6.8, INK, s, true);
            q.line(&[(50.0, 58.0), (50.0, 64.0)], 1.9, INK);
            q.oval(50.0, 57.0, (5.0, 3.7), 0.0, INK);
            q.oval(48.6, 55.8, (1.6, 0.9), 0.0, Color::WHITE.alpha(0.55));
        }
        Kind::Cat => {
            let (fur, dark, light) = (rgb(0xf0d6ae), rgb(0xd3a468), rgb(0xfffaf0));
            for side in [-1.0, 1.0f32] {
                let x = |x: f32| 50.0 + side * x;
                let e = q.turn(side * sway * 3.0, x(22.0), 30.0);
                e.poly(&[(x(8.0), 27.0), (x(28.0), 5.0), (x(35.0), 42.0)], fur);
                e.poly(&[(x(16.0), 25.0), (x(26.5), 12.0), (x(30.0), 34.0)], rgb(0xf0a9b4));
            }
            q.oval(50.0, 53.0, (36.0, 30.0), 0.0, fur);
            for x in [-9.0, 0.0, 9.0f32] {
                q.line(&[(50.0 + x, 25.0 + x.abs() * 0.15), (50.0 + x * 0.8, 35.0 - x.abs() * 0.2)], 3.4, dark);
            }
            for side in [-1.0, 1.0f32] {
                let x = |x: f32| 50.0 + side * x;
                q.line(&[(x(35.0), 50.0), (x(27.0), 52.0)], 3.0, dark);
                q.line(&[(x(34.0), 59.0), (x(27.0), 59.0)], 3.0, dark);
            }
            q.oval(43.0, 66.0, (10.5, 8.5), 0.0, light);
            q.oval(57.0, 66.0, (10.5, 8.5), 0.0, light);
            eyes(q, 50.0, 15.5, 7.6, Some(rgb(0x58aef0)), INK, s);
            for (side, y) in [(-1.0, 63.0), (-1.0, 68.0), (1.0, 63.0), (1.0, 68.0f32)] {
                q.line(&[(50.0 + side * 17.0, y), (50.0 + side * 40.0, y + (y - 65.0) * 1.6 - sway)], 1.1, rgb(0xa98a62).alpha(0.8));
            }
            mouth(q, 67.0, 7.0, INK, s, true);
            q.shape(&[(45.5, 60.0), (54.5, 60.0), (50.0, 65.5)], rgb(0xee8296));
        }
        // A lineolated parakeet: plain green in front, with dark bars from the crown down the neck.
        Kind::Bird => {
            let (green, light, bar) = (rgb(0x3fae4e), rgb(0x62c86c), rgb(0x14301c));
            q.shape(&[(50.0, 17.0), (71.0, 21.0), (84.0, 40.0), (84.0, 62.0), (70.0, 79.0), (50.0, 83.0), (30.0, 79.0), (16.0, 62.0), (16.0, 40.0), (29.0, 21.0)], green);
            q.oval(50.0, 61.0, (25.0, 19.0), 0.0, light);
            // Each bar hangs a little, like the edge of a feather.
            let feather = |x: f32, y: f32, w: f32| q.line(&[(x - w, y), (x, y + 2.2), (x + w, y)], 2.3, bar);
            for (y, all) in [(21.5, &[-11.0, 0.0, 11.0][..]), (27.5, &[-17.0, -5.8, 5.8, 17.0])] {
                all.iter().for_each(|x| feather(50.0 + x + sway, y + x.abs() * 0.12, 4.0));
            }
            for side in [-1.0, 1.0f32] {
                for (x, y) in [(27.0, 34.0), (31.0, 41.5), (32.0, 49.0), (31.5, 56.5), (30.0, 64.0), (25.5, 71.0)] {
                    feather(50.0 + side * x, y, 3.2);
                }
                q.dot(50.0 + side * 17.0, 46.0, 9.0, rgb(0xa9dfae));
            }
            eyes(q, 46.0, 17.0, 6.8, None, INK, s);
            let o = s.mouth * 8.0;
            if o > 0.8 {
                q.shape(&[(43.5, 62.0), (56.5, 62.0), (53.0, 69.0 + o), (47.0, 69.0 + o)], rgb(0x7a3a3f));
            }
            // Short, broad and pale, like horn.
            q.shape(&[(41.5, 57.0), (50.0, 52.5), (58.5, 57.0), (57.0, 65.0), (50.5, 73.0 - o * 0.5), (43.0, 65.0)], rgb(0xe8d3cc));
            q.line(&[(50.0, 58.0), (50.3, 67.0 - o * 0.4)], 1.3, Color::WHITE.alpha(0.6));
            q.oval(50.0, 54.0, (7.6, 3.4), 0.0, rgb(0xcfa9a6));
            q.dot(47.0, 54.0, 1.0, INK.alpha(0.7));
            q.dot(53.0, 54.0, 1.0, INK.alpha(0.7));
        }
        Kind::Pony => {
            let (coat, light, mane, shine) = (BLACK, rgb(0x30303c), rgb(0x0d0d13), rgb(0x4b4b62));
            q.shape(
                &[(50.0, 8.0), (74.0, 18.0), (81.0 + sway * 2.0, 44.0), (74.0 + sway * 3.0, 66.0), (62.0, 40.0), (38.0, 40.0), (26.0 + sway * 3.0, 66.0), (19.0 + sway * 2.0, 44.0), (26.0, 18.0)],
                mane,
            );
            for side in [-1.0, 1.0f32] {
                let x = 50.0 + side * 19.0;
                let e = q.turn(side * (14.0 + sway * 6.0), x, 26.0);
                e.shape(&[(x - 7.0, 27.0), (x - 5.5, 12.0), (x, 3.0), (x + 5.5, 12.0), (x + 7.0, 27.0)], coat);
                e.shape(&[(x - 3.4, 25.0), (x - 2.6, 14.0), (x, 8.5), (x + 2.6, 14.0), (x + 3.4, 25.0)], rgb(0x45404f));
            }
            q.shape(&[(50.0, 17.0), (70.0, 25.0), (75.0, 45.0), (68.0, 63.0), (50.0, 72.0), (32.0, 63.0), (25.0, 45.0), (30.0, 25.0)], coat);
            q.oval(50.0, 72.0, (23.5, 17.0), 0.0, light);
            q.oval(41.0, 68.0, (2.6, 3.8), 14.0, mane);
            q.oval(59.0, 68.0, (2.6, 3.8), -14.0, mane);
            q.shape(&[(36.0, 15.0), (50.0, 9.0), (64.0, 15.0), (60.0, 29.0), (52.0 + sway * 2.0, 39.0), (46.0, 30.0), (38.0 + sway, 34.0)], mane);
            q.line(&[(45.0, 14.0), (47.0, 22.0), (51.0 + sway, 31.0)], 1.5, shine);
            q.line(&[(54.0, 13.0), (56.0, 20.0), (56.0 + sway, 27.0)], 1.5, shine);
            let (iris, lids) = if s.red { (rgb(0xf0282e), s.blink.max(0.4)) } else { (rgb(0xb79bf5), s.blink) };
            eyes(q, 46.0, 17.0, 7.0, Some(iris), PALE, &Pose { blink: lids, ..*s });
            mouth(q, 79.0, 8.0, PALE, s, false);
        }
    }
}

/// A vaporizer and its cloud, on the thigh of the pony.
fn vape(q: Pen) {
    let q = q.turn(14.0, 24.0, 59.0);
    let mint = rgb(0x5fe0c0);
    q.line(&[(24.0, 57.5), (24.0, 64.0)], 6.0, mint);
    q.line(&[(24.0, 51.5), (24.0, 54.0)], 2.6, mint);
    q.line(&[(24.0, 58.0), (24.0, 60.5)], 1.8, BLACK);
    q.dot(24.0, 64.3, 0.9, BLACK);
    for (x, y, r) in [(28.5, 50.0, 2.0), (32.0, 47.8, 2.9), (36.3, 48.6, 2.4), (33.0, 50.4, 2.2)] {
        q.dot(x, y, r, Color::WHITE);
    }
}

/// What is black gets a thin light rim, or it would be lost on a dark bar and at night.
fn rimmed(q: Pen, k: Kind, draw: impl Fn(Pen)) {
    if k == Kind::Pony && q.flat.is_none() {
        let w = 1.1 / q.thick(1.0);
        for i in 0..8 {
            let (s, c) = (i as f32 / 8.0 * TAU).sin_cos();
            draw(Pen { flat: Some(rgb(0x8f8fa8)), ..q.shift(c * w, s * w) });
        }
    }
    draw(q)
}

// The whole animal.

/// All of it, looking to the right. Its feet are at 92 of 100.
fn whole(q: Pen, k: Kind, s: &Pose) {
    let step = |i: usize| (s.t * 11.0 + [0.0, PI, PI * 0.9, 0.1][i]).sin() * 7.0 * s.walk;
    let breath = (s.t * 2.2).sin() * 0.7;
    let wag = (s.t * (4.0 + 9.0 * s.swing)).sin();
    let head = |q: Pen, x: f32, y: f32, d: f32| face(q.with([d, 0.0, 0.0, d, x - 50.0 * d, y - 50.0 * d + breath]), k, s);
    match k {
        Kind::Dog => {
            let (fur, dark, cream) = (rgb(0xcf9a63), rgb(0xa8733f), rgb(0xfaead2));
            let far = fur.mix(dark, 0.6);
            let leg = |x: f32, i: usize, c: Color| {
                q.line(&[(x, 68.0), (x + step(i) * 0.5 - 0.8, 79.0), (x + step(i), 89.0)], 5.0, c);
                q.oval(x + step(i) + 1.2, 90.3, (3.9, 2.4), 0.0, if c == far { c } else { cream });
            };
            // A thin tail that curls over its back.
            let w = wag * 5.0 * (0.4 + s.swing);
            q.line(&[(29.0, 60.0), (19.0, 54.0), (15.0 + w * 0.4, 44.0), (19.0 + w, 36.0), (26.0 + w, 38.0)], 4.2, fur.mix(dark, 0.35));
            leg(33.0, 0, far);
            leg(58.0, 1, far);
            q.shape(&[(24.0, 63.0), (30.0, 54.5 - breath), (45.0, 55.5 - breath), (57.0, 48.0), (68.0, 52.0), (68.0, 65.0), (60.0, 73.0), (46.0, 70.0), (30.0, 73.0)], fur);
            q.shape(&[(60.0, 55.0), (69.0, 56.0), (67.0, 67.0), (59.0, 73.0), (55.0, 66.0)], cream);
            leg(28.0, 2, fur);
            leg(62.0, 3, fur);
            q.line(&[(55.0, 53.0), (63.0, 57.5), (72.5, 53.5)], 3.2, rgb(0xd8433e));
            q.dot(64.0, 60.5, 2.8, rgb(0xf4c542));
            head(q, 65.0, 34.0, 0.68);
        }
        Kind::Cat => {
            let (fur, dark, light) = (rgb(0xf0d6ae), rgb(0xd3a468), rgb(0xfffaf0));
            let far = fur.mix(dark, 0.4);
            let leg = |x: f32, i: usize, c: Color| {
                q.line(&[(x, 72.0), (x + step(i) * 0.5, 81.0), (x + step(i), 89.0)], 7.0, c);
                q.oval(x + step(i) + 1.2, 90.0, (4.8, 2.9), 0.0, if c == far { c } else { light });
            };
            let sw = (s.t * 1.7).sin() * (4.0 + 6.0 * s.swing);
            let tail = [(22.0, 66.0), (11.0, 62.0), (8.0, 46.0), (13.0 + sw, 32.0), (9.0 + sw * 1.8, 22.0)];
            q.line(&tail, 6.0, fur);
            q.line(&tail[3..], 6.0, dark);
            leg(30.0, 0, far);
            leg(60.0, 1, far);
            q.shape(&[(19.0, 66.0), (27.0, 54.0 - breath), (45.0, 53.0 - breath), (63.0, 50.0), (70.0, 62.0), (64.0, 77.0), (44.0, 78.0), (24.0, 78.0)], fur);
            for x in [30.0, 39.0, 48.0] {
                q.line(&[(x, 54.5 - breath), (x + 1.5, 64.0)], 3.4, dark);
            }
            q.shape(&[(60.0, 62.0), (69.0, 63.0), (65.0, 76.0), (55.0, 77.0)], light);
            leg(25.0, 2, fur);
            leg(65.0, 3, fur);
            head(q, 70.0, 40.0, 0.58);
        }
        Kind::Bird => {
            let (green, light, bar) = (rgb(0x3fae4e), rgb(0x62c86c), rgb(0x14301c));
            let (wing, foot) = (rgb(0x2f9742), rgb(0xcfa9a6));
            let hop = (s.t * 11.0).sin().abs() * 5.0 * s.walk;
            for (x, i) in [(42.0, 0), (56.0, 1)] {
                let x = x + step(i) * 0.4;
                q.line(&[(x, 82.0), (x, 89.0)], 3.0, foot);
                q.line(&[(x - 5.0, 91.0), (x, 88.8), (x + 6.0, 91.0)], 2.6, foot);
            }
            let q = q.shift(0.0, -hop);
            // A short tail, dark at the tip.
            for (d, c) in [(-9.0, rgb(0x1f6b34)), (8.0, rgb(0x2a8a44)), (0.0, wing)] {
                let f = q.turn(d + wag * 2.5 * (0.4 + s.swing), 32.0, 72.0);
                f.line(&[(32.0, 72.0), (16.0, 85.0)], 8.0, c);
                f.line(&[(18.0, 83.4), (15.5, 85.4)], 7.0, bar);
            }
            // Stocky, with hardly any neck.
            q.shape(&[(37.0, 38.0), (60.0, 36.0), (74.0, 52.0), (74.0, 72.0), (60.0, 86.0 + breath * 0.5), (40.0, 86.0 + breath * 0.5), (26.0, 74.0), (26.0, 54.0)], green);
            q.oval(59.0, 69.0, (13.5, 14.5), -8.0, light);
            for (x, y) in [(69.5, 60.0), (70.5, 67.0), (69.0, 74.0)] {
                q.line(&[(x - 2.6, y), (x, y + 1.8), (x + 2.6, y - 0.4)], 1.7, bar);
            }
            head(q, 56.0, 36.0, 0.64);
            // The wing: up and down when it is excited.
            let flap = 10.0 + (s.t * 22.0).sin() * 48.0 * s.swing;
            let w = q.turn(flap - 8.0, 36.0, 56.0);
            w.shape(&[(33.0, 50.0), (45.0, 53.0), (47.0, 65.0), (38.0, 76.0), (20.0, 85.0), (21.0, 66.0)], wing);
            w.shape(&[(31.0, 52.0), (40.0, 51.0), (38.0, 56.0), (28.0, 59.0)], bar);
            for (n, (x, y)) in [(27.5, 63.0), (35.0, 61.5), (42.5, 60.0), (26.0, 69.5), (33.5, 68.0), (41.0, 66.5), (25.0, 76.0), (32.0, 74.5)].into_iter().enumerate() {
                let r = if n < 6 { 3.0 } else { 2.6 };
                w.line(&[(x - r, y), (x, y + 2.2), (x + r, y - 0.6)], 1.9, bar);
            }
        }
        Kind::Pony => {
            let (coat, mane, shine) = (BLACK, rgb(0x0d0d13), rgb(0x4b4b62));
            let far = rgb(0x14141a);
            let leg = |x: f32, i: usize, c: Color| {
                let f = (x + step(i), 88.0);
                q.line(&[(x, 62.0), (x + step(i) * 0.35, 75.0), f], 7.4, c);
                q.line(&[(f.0 - 1.0, 90.0), (f.0 + 2.0, 90.0)], 5.6, if c == far { c } else { rgb(0x34343f) });
            };
            let w = wag * 4.0 * (0.4 + s.swing);
            q.shape(&[(19.0, 50.0), (9.0 + w * 0.4, 52.0), (3.0 + w, 68.0), (7.0 + w * 1.4, 82.0), (13.0 + w, 74.0), (17.0, 60.0)], mane);
            q.line(&[(14.0, 54.0), (8.5 + w * 0.8, 65.0), (8.5 + w * 1.2, 75.0)], 1.0, shine);
            leg(29.0, 0, far);
            leg(58.0, 1, far);
            q.shape(&[(16.0, 55.0), (23.0, 45.0 - breath), (42.0, 46.0 - breath), (55.0, 42.0), (62.0, 26.0), (76.0, 32.0), (72.0, 52.0), (64.0, 67.0), (42.0, 69.0), (22.0, 68.0)], coat);
            leg(23.0, 2, coat);
            leg(64.0, 3, coat);
            vape(q.shift(step(2) * 0.15, 0.0));
            q.shape(&[(66.0, 14.0), (56.0, 20.0), (49.0 + w * 0.3, 34.0), (48.0 + w * 0.5, 48.0), (57.0, 44.0), (63.0, 32.0)], mane);
            q.line(&[(58.0, 23.0), (53.0 + w * 0.3, 34.0), (52.0 + w * 0.4, 43.0)], 1.0, shine);
            head(q, 74.0, 29.0, 0.54);
        }
    }
}

// On the bar.

/// The face as it is now on the bar: it rests, and moves for a moment every few seconds.
pub fn small(ui: &mut Ui, r: Rect) {
    let p = &ui.st.pet;
    let t = p.lively.map_or(0.0, |l| l.elapsed().as_secs_f32().min(LIVELY));
    let on = (t / LIVELY * PI).sin().max(0.0);
    let talks = p.says.is_some();
    let sad = p.home.wants().is_some();
    let s = Pose {
        t,
        blink: if (0.25..0.42).contains(&t) || (0.6..0.75).contains(&t) { 1.0 } else { 0.0 },
        joy: p.home.content() && t > 0.9 && !p.red_eyes(),
        red: p.red_eyes(),
        sad,
        mouth: if talks { (t * 12.0).sin().abs() * on } else { 0.0 },
        tilt: (t * 5.0).sin() * 9.0 * on,
        swing: on,
        walk: 0.0,
    };
    let d = r.w.min(r.h);
    let up = if sad { 0.0 } else { (t * 7.0).sin().abs() * 3.0 * on };
    let mut q = Pen::new(ui.p, r.cx() - d / 2.0, r.cy() - d / 2.0 - up, d);
    if p.home.here().is_none() {
        q.flat = Some(ui.c.faint);
    }
    rimmed(q, p.home.who, |q| face(q, p.home.who, &s));
}

// The panel.

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area().inset(PAD, PAD);
    let (home, who, now) = (&st.pet.home, st.pet.shown(), util::now());
    purse(ui, &mut a);
    // A dot for those that want something.
    let tab = |k: Kind| format!("{}{}", k.name(), if k != who && home.wish(k).is_some() { " •" } else { "" });
    ui.segments(a.cut_top(36.0), &Kind::ALL.map(|k| (tab(k), k == who, Act::Pet(PetDo::Choose(k)))));
    a.cut_top(10.0);
    // On a small screen the meadow gives way.
    let s = a.cut_top(SCENE.min(a.h - 182.0).max(120.0));
    let (mine, away) = (home.has(who), home.stays(who));
    if mine {
        scene(ui, s);
        a.cut_top(10.0);
        needs(ui, a.cut_top(50.0));
        foods(ui, a.cut_top(76.0));
    } else {
        shadow(ui, s, who, away.is_some());
        a.cut_top(10.0);
        let r = a.cut_top(126.0).inset(0.0, 4.0);
        match away {
            Some(until) => resting(ui, r, who, until - now),
            None => offer(ui, r, who),
        }
    }
    let mut row = a.cut_top(46.0).inset(0.0, 3.0);
    let b = if mine {
        let (earn, _, stable) = (row.cut_left(118.0), row.cut_left(8.0), row.cut_left(104.0));
        row.cut_left(8.0);
        // Nobody should lose a pet for a week by a slip of the hand.
        let tip = format!("{} {} Wuwabucks", tr("It stays there for a week. Then you can bring it back for"), who.fee());
        let (words, k) = if st.pet.sure { (tr("For a week?"), Look::Primary) } else { (tr("Stable"), Look::Normal) };
        let s = ui.button(stable, None, words, k, Act::Pet(PetDo::Stable(who)));
        (s.detail, s.tip) = (tip.clone(), Some(tip));
        [earn, row]
    } else {
        let b = row.columns(2, 8.0);
        [b[0], b[1]]
    };
    let earn = format!("{} +{}", tr("Earn"), home.wage());
    ui.button(b[0], None, &earn, Look::Normal, Act::Pet(PetDo::Earn)).detail = tr("One click, one Wuwabuck. Two if your pet is happy").into();
    ui.out.spots.last_mut().unwrap().tip = Some(tr("One click, one Wuwabuck. Two if your pet is happy").into());
    let w = ui.p.measure(&earn, 13.0, 600);
    coin(ui.p, b[0].cx() - w / 2.0 - 16.0, b[0].cy(), 8.5);
    match &st.pet.game {
        _ if away.is_some_and(|t| now < t || home.coins < who.fee()) => ui.button(b[1], None, &format!("{} {}", tr("Bring back for"), who.fee()), Look::Quiet, Act::None),
        _ if away.is_some() => ui.button(b[1], None, &format!("{} {}", tr("Bring back for"), who.fee()), Look::Primary, Act::Pet(PetDo::Fetch(who))),
        _ if !mine => {
            let k = if home.coins >= who.price() { Look::Primary } else { Look::Normal };
            ui.button(b[1], None, &format!("{} {}", tr("Buy for"), who.price()), k, Act::Pet(PetDo::Buy(who)))
        }
        Some(_) => ui.button(b[1], None, tr("Now!"), Look::Primary, Act::Pet(PetDo::Press)),
        None => {
            let s = ui.button(b[1], None, game_name(home.who), Look::Primary, Act::Pet(PetDo::Play));
            let most = TREAT + ROUNDS as u64 * PRIZE;
            let tip = format!("+{TREAT}-{most} Wuwabucks, {} -{:.0}%", tr("Food"), EFFORT * 100.0);
            (s.detail, s.tip) = (tip.clone(), Some(tip));
            s
        }
    };
    for (at, p) in &st.pet.pops {
        if let Pop::Coins(n) = p {
            let t = (at.elapsed().as_secs_f32() / POP).min(1.0);
            // Each in a lane of its own, so that fast clicks stay readable.
            let lane = ((at.duration_since(st.pet.born).as_millis() / 7 % 9) as f32 - 4.0) * 15.0;
            let (x, y) = (b[0].cx() + lane, b[0].y - 6.0 - 46.0 * (1.0 - (1.0 - t).powi(2)));
            let see = 1.0 - t.powi(3);
            let w = ui.p.measure(&format!("+{n}"), 15.0, 700) + 14.0;
            ui.p.fill(rect(x - w / 2.0, y - 11.0, w, 22.0), 11.0, rgb(0x1b1c26).alpha(0.86 * see));
            ui.center(&format!("+{n}"), rect(x - 30.0, y - 12.0, 60.0, 24.0), 15.0, 700, rgb(0xffcf4d).alpha(see));
        }
    }
    if let Some(t) = st.pet.frightens() {
        fright(ui, t);
    }
}
/// The other side of the pony. Nothing flashes, for that can harm people.
fn fright(ui: &mut Ui, t: f32) {
    let a = ui.p.area();
    ui.p.fill(a, 24.0, rgb(0x060205));
    let (x, y) = (a.cx(), a.cy());
    let near = 1.0 - (1.0 - (t / 0.22).min(1.0)).powi(3);
    for i in 0..9 {
        ui.p.circle(x, y, (a.w * 0.5 - 2.0) * near * (1.0 - i as f32 * 0.09), rgb(0x8a0a12).alpha(0.07));
    }
    ui.p.clip(a.inset(2.0, 2.0));
    let d = a.w * (0.45 + 0.5 * near + 0.06 * t);
    let (dx, dy) = ((t * 71.0).sin() * 5.0, (t * 93.0).sin() * 5.0);
    let q = Pen::new(ui.p, x - d / 2.0 + dx, y - d * 0.56 + dy, d).turn((t * 57.0).sin() * 2.5, 50.0, 60.0);
    // Long, and hardly to be told from the dark.
    let rim = 1.2;
    for (more, coat) in [(rim, rgb(0x6d1218)), (0.0, rgb(0x0d090c))] {
        for side in [-1.0, 1.0f32] {
            let x = |x: f32| 50.0 + side * x;
            q.poly(&[(x(9.0 - more), 26.0), (x(23.0), 0.0 - more * 2.0), (x(29.0 + more), 34.0)], coat);
        }
        let m = more;
        q.shape(
            &[
                (50.0, 14.0 - m),
                (72.0 + m, 24.0),
                (78.0 + m, 46.0),
                (69.0 + m, 66.0),
                (72.0 + m, 88.0),
                (62.0, 110.0 + m),
                (50.0, 114.0 + m),
                (38.0, 110.0 + m),
                (28.0 - m, 88.0),
                (31.0 - m, 66.0),
                (22.0 - m, 46.0),
                (28.0 - m, 24.0),
            ],
            coat,
        );
    }
    for side in [-1.0, 1.0f32] {
        let x = |x: f32| 50.0 + side * x;
        q.shape(&[(x(6.0), 47.0), (x(14.0), 34.0), (x(27.0), 32.0), (x(25.0), 48.0), (x(15.0), 54.0)], Color::BLACK);
        for (r, col) in [(8.5, rgb(0xb00d16).alpha(0.35)), (6.4, rgb(0xe3141d)), (3.4, rgb(0xff6a4a))] {
            q.dot(x(16.5), 43.0, r, col);
        }
        q.dot(x(16.5), 43.0, 1.3, Color::BLACK);
        // What runs down from the eyes.
        q.line(&[(x(15.0), 50.0), (x(16.5), 60.0), (x(15.5), 60.0 + 12.0 * near)], 1.6, rgb(0x9a0c14));
        q.oval(x(5.5), 63.0, (2.0, 3.4), side * -16.0, Color::BLACK);
    }
    // The jaw drops.
    let low = 78.0 + 28.0 * near;
    q.shape(&[(31.0, 74.0), (50.0, 69.0), (69.0, 74.0), (66.0, low - 6.0), (50.0, low + 2.0), (34.0, low - 6.0)], rgb(0x3c0208));
    for i in 0..7 {
        let x = 34.0 + i as f32 * 5.35;
        let bend = ((x - 50.0) / 19.0).powi(2);
        let long = if i % 2 == 0 { 10.0 } else { 7.0 };
        q.poly(&[(x - 2.6, 71.0 + bend * 3.0), (x + 2.6, 71.0 + bend * 3.0), (x, 71.0 + bend * 3.0 + long)], rgb(0xd9cfb8));
        let y = low - bend * 6.0;
        q.poly(&[(x - 2.5, y), (x + 2.5, y), (x, y - long * 0.85)], rgb(0xc9bea6));
    }
    ui.p.unclip();
    // Whatever is behind it cannot be clicked now.
    ui.spot(a, "", 24.0, Act::None).glow = None;
}
fn purse(ui: &mut Ui, a: &mut Rect) {
    let c = ui.c;
    let gear = rect(a.right() - 28.0, a.y - 3.0, 30.0, 30.0);
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Islands)));
    let mut t = rect(a.x, a.y, a.w - 36.0, a.h);
    title(ui, &mut t, ui.st.pet.shown().name(), "");
    let words = format!("{} Wuwabucks", ui.st.pet.home.coins);
    let w = ui.p.measure(&words, 13.0, 600).ceil() + 2.0;
    let r = rect(gear.x - 8.0 - w, a.y, w, 24.0);
    ui.right(&words, r, 13.0, 600, c.text);
    coin(ui.p, r.x - 13.0, r.cy(), 8.0);
    a.cut_top(34.0);
}
pub fn coin(p: &Painter, x: f32, y: f32, r: f32) {
    p.circle(x, y, r, rgb(0xb97c14));
    p.circle(x, y - r * 0.08, r * 0.92, rgb(0xffcf4d));
    p.circle(x, y - r * 0.08, r * 0.72, rgb(0xf0b22e));
    let at = |a: f32, b: f32| (x + a * r, y + b * r);
    p.polygon(
        &[
            at(-0.46, -0.36),
            at(-0.28, -0.36),
            at(-0.18, 0.04),
            at(0.0, -0.3),
            at(0.18, 0.04),
            at(0.28, -0.36),
            at(0.46, -0.36),
            at(0.22, 0.32),
            at(0.08, 0.32),
            at(0.0, 0.12),
            at(-0.08, 0.32),
            at(-0.22, 0.32),
        ],
        Color::WHITE,
    );
}
/// One that has not been bought, or is in the stable: nothing but its shadow.
fn shadow(ui: &mut Ui, r: Rect, who: Kind, stabled: bool) {
    let (top, low) = if stabled { (0x4a3527, 0x8a6446) } else { (0x464c66, 0x767e9c) };
    ui.p.fill_gradient(r, 18.0, &[(0.0, rgb(top)), (1.0, rgb(low))], false);
    if stabled {
        for i in 1..8 {
            let x = r.x + r.w * i as f32 / 8.0;
            ui.p.line(&[(x, r.y + 2.0), (x, r.bottom() - 2.0)], 1.5, Color::BLACK.alpha(0.18));
        }
    }
    let (ground, d) = (r.bottom() - 30.0, (r.h * 0.78).min(180.0));
    Pen::new(ui.p, 0.0, 0.0, 100.0).oval(r.cx(), ground + 1.0, (d * 0.4, 7.0), 0.0, Color::BLACK.alpha(0.22));
    let mut q = Pen::new(ui.p, r.cx() - d / 2.0, ground - d * 0.915, d);
    q.flat = Some(rgb(0x12131b));
    whole(q, who, &Pose::default());
    if stabled {
        // It looks out over the door of its box.
        let (x, w, y) = (r.cx() - 116.0, 232.0, r.bottom() - 74.0);
        ui.p.fill(rect(x, y, w, 68.0), 6.0, rgb(0xa9784f));
        for i in 1..5 {
            let x = x + w * i as f32 / 5.0;
            ui.p.line(&[(x, y + 12.0), (x, y + 58.0)], 1.5, Color::BLACK.alpha(0.25));
        }
        ui.p.line(&[(x + 14.0, y + 56.0), (x + w - 14.0, y + 14.0)], 9.0, rgb(0xc79568));
        for y in [y, y + 58.0] {
            ui.p.fill(rect(x - 4.0, y, w + 8.0, 10.0), 4.0, rgb(0xd4a478));
        }
    }
    let l = rect(r.right() - 44.0, r.y + 12.0, 32.0, 32.0);
    ui.p.fill(l, 16.0, Color::BLACK.alpha(0.35));
    ui.p.icon(g::LOCK, l, 15.0, Color::WHITE);
}
fn breed(k: Kind) -> &'static str {
    match k {
        Kind::Dog => tr("Chihuahua"),
        Kind::Cat => tr("Cream tabby"),
        Kind::Bird => tr("Lineolated parakeet"),
        Kind::Pony => tr("Black pony"),
    }
}
/// What it costs, and how far the purse is from that.
fn offer(ui: &mut Ui, r: Rect, who: Kind) {
    let (c, coins, price) = (ui.c, ui.st.pet.home.coins, who.price());
    ui.p.fill(r, 14.0, c.card);
    let mut a = r.inset(16.0, 14.0);
    let l = a.cut_top(24.0);
    ui.text(breed(who), l, 14.5, 600, c.text);
    ui.right(&price.to_string(), l, 14.5, 600, c.text);
    let w = ui.p.measure(&price.to_string(), 14.5, 600);
    coin(ui.p, l.right() - w - 14.0, l.cy(), 8.0);
    a.cut_top(12.0);
    let bar = a.cut_top(8.0);
    ui.p.fill(bar, 4.0, c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * (coins as f32 / price as f32).min(1.0)).max(8.0), 8.0), 4.0, if coins >= price { c.good } else { c.accent });
    a.cut_top(8.0);
    let words = if coins >= price { tr("You can afford it!").to_string() } else { format!("{}: {}", tr("Still to earn"), price - coins) };
    ui.text(&words, a.cut_top(22.0), 12.5, 400, c.dim);
}
/// So long until it may leave the stable.
fn left(secs: i64) -> String {
    match secs {
        86400.. => format!("{} d {} h", secs / 86400, secs % 86400 / 3600),
        3600.. => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
        60.. => format!("{} min", secs / 60),
        _ => format!("{} s", secs.max(0)),
    }
}
/// In the stable: how much longer, and what it costs to bring it back.
fn resting(ui: &mut Ui, r: Rect, who: Kind, secs: i64) {
    let (c, coins, fee) = (ui.c, ui.st.pet.home.coins, who.fee());
    ui.p.fill(r, 14.0, c.card);
    let mut a = r.inset(16.0, 14.0);
    let l = a.cut_top(24.0);
    ui.text(tr("In the stable"), l, 14.5, 600, c.text);
    ui.right(&fee.to_string(), l, 14.5, 600, c.text);
    let w = ui.p.measure(&fee.to_string(), 14.5, 600);
    coin(ui.p, l.right() - w - 14.0, l.cy(), 8.0);
    a.cut_top(12.0);
    let bar = a.cut_top(8.0);
    ui.p.fill(bar, 4.0, c.track);
    let over = 1.0 - (secs as f32 / STAY as f32).clamp(0.0, 1.0);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * over).max(8.0), 8.0), 4.0, if secs <= 0 { c.good } else { c.accent });
    a.cut_top(8.0);
    let words = if secs > 0 {
        format!("{} {}", tr("You can bring it back in"), left(secs))
    } else if coins < fee {
        format!("{}: {}", tr("Still to earn"), fee - coins)
    } else {
        tr("It is rested and wants to come back!").to_string()
    };
    ui.text(&words, a.cut_top(22.0), 12.5, 400, c.dim);
}
fn needs(ui: &mut Ui, a: Rect) {
    let c = ui.c;
    for (n, r) in Need::ALL.into_iter().zip(a.columns(3, 14.0)) {
        let v = ui.st.pet.home.need(n);
        let col = if v < LOW {
            c.bad
        } else if v < 0.6 {
            c.warn
        } else {
            c.good
        };
        let l = rect(r.x, r.y, r.w, 20.0);
        ui.text(need_name(n), l, 12.0, 400, c.dim);
        ui.right(&format!("{:.0}%", v * 100.0), l, 12.0, 600, c.text);
        let bar = rect(r.x, r.y + 24.0, r.w, 8.0);
        ui.p.fill(bar, 4.0, c.track);
        ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(8.0), 8.0), 4.0, col);
    }
}
fn foods(ui: &mut Ui, a: Rect) {
    let (c, home) = (ui.c, &ui.st.pet.home);
    for (i, r) in a.inset(0.0, 4.0).columns(3, 8.0).into_iter().enumerate() {
        let (price, much) = DISHES[i];
        let can = home.coins >= price;
        ui.p.fill(r, 14.0, c.card);
        let name = dish(home.who, i);
        let s = ui.spot(r, name, 14.0, Act::Pet(PetDo::Feed(i)));
        s.detail = format!("{price} Wuwabucks, +{:.0}%", much * 100.0);
        s.tip = Some(format!("{name}: {} +{:.0}%", tr("Food"), much * 100.0));
        let mut q = r.inset(7.0, 0.0);
        let d = 38.0;
        let pic = q.cut_left(d).center(d, d);
        meal(Pen::new(ui.p, pic.x, pic.y, d), home.who, i);
        q.cut_left(6.0);
        // Long names in smaller letters.
        let size = 12.5 * (q.w / (ui.p.measure(name, 12.5, 600) + 1.0)).min(1.0);
        ui.text(name, rect(q.x, q.cy() - 18.0, q.w, 18.0), size, 600, if can { c.text } else { c.dim });
        coin(ui.p, q.x + 6.5, q.cy() + 10.0, 6.0);
        ui.text(&price.to_string(), rect(q.x + 17.0, q.cy() + 1.0, q.w - 17.0, 18.0), 12.0, 400, if can { c.dim } else { c.bad });
    }
}
/// What is on the menu, in the square.
fn meal(q: Pen, k: Kind, i: usize) {
    let bowl = |inside: Color| {
        q.oval(50.0, 52.0, (38.0, 11.0), 0.0, rgb(0x3f6fb5));
        q.oval(50.0, 51.0, (33.0, 8.0), 0.0, inside);
        q.poly(&[(12.0, 53.0), (88.0, 53.0), (78.0, 82.0), (22.0, 82.0)], rgb(0x4f86d6));
        q.oval(50.0, 53.5, (38.0, 6.0), 0.0, rgb(0x4f86d6));
    };
    let bits = |all: &[(f32, f32)], r: f32, c: Color| all.iter().for_each(|b| q.dot(b.0, b.1, r, c));
    match (k, i) {
        (Kind::Dog, 0) => {
            bits(&[(30.0, 45.0), (43.0, 38.0), (57.0, 38.0), (70.0, 45.0), (50.0, 45.0)], 9.0, rgb(0xa8672f));
            bowl(rgb(0xa8672f));
            bits(&[(33.0, 47.0), (45.0, 44.0), (57.0, 44.0), (67.0, 47.0)], 7.0, rgb(0xc4824a));
        }
        (Kind::Dog, 1) => {
            let q = q.turn(-35.0, 50.0, 50.0);
            q.line(&[(26.0, 50.0), (74.0, 50.0)], 15.0, rgb(0xf6ecd8));
            for (x, y) in [(20.0, 41.0), (20.0, 59.0), (80.0, 41.0), (80.0, 59.0)] {
                q.dot(x, y, 11.5, rgb(0xf6ecd8));
            }
        }
        (Kind::Dog, _) => {
            q.shape(&[(18.0, 40.0), (42.0, 20.0), (74.0, 26.0), (86.0, 52.0), (66.0, 76.0), (44.0, 66.0), (24.0, 70.0)], rgb(0xf3d3c4));
            q.shape(&[(25.0, 42.0), (44.0, 27.0), (70.0, 32.0), (79.0, 52.0), (64.0, 68.0), (45.0, 59.0), (29.0, 62.0)], rgb(0xc7463f));
            q.oval(60.0, 46.0, (10.0, 7.5), 20.0, rgb(0xf6ecd8));
        }
        (Kind::Cat, 0) => bowl(rgb(0xfdfdfd)),
        (Kind::Cat, 1) => {
            q.poly(&[(72.0, 50.0), (94.0, 30.0), (90.0, 50.0), (94.0, 70.0)], rgb(0x4d8fc4));
            q.oval(46.0, 50.0, (36.0, 20.0), 0.0, rgb(0x64aee0));
            q.oval(46.0, 57.0, (28.0, 11.0), 0.0, rgb(0xcdeaf8));
            q.line(&[(34.0, 38.0), (39.0, 50.0), (34.0, 62.0)], 2.6, rgb(0x3f7fb0));
            q.dot(24.0, 45.0, 3.8, INK);
        }
        (Kind::Cat, _) => {
            q.line(&[(74.0, 30.0), (48.0, 26.0), (28.0, 42.0), (30.0, 64.0), (50.0, 74.0)], 19.0, rgb(0xf58f6c));
            for (a, b) in [((55.0, 18.0), (52.0, 35.0)), ((34.0, 24.0), (42.0, 40.0)), ((20.0, 50.0), (38.0, 52.0))] {
                q.line(&[a, b], 3.0, rgb(0xffc7ae));
            }
            q.poly(&[(50.0, 66.0), (76.0, 66.0), (66.0, 76.0), (76.0, 88.0), (50.0, 82.0)], rgb(0xe9704b));
            q.dot(72.0, 27.0, 3.2, INK);
        }
        (Kind::Bird, 0) => {
            for (n, (x, y)) in [(32.0, 40.0), (52.0, 30.0), (70.0, 42.0), (42.0, 60.0), (62.0, 62.0), (26.0, 66.0), (78.0, 68.0), (50.0, 80.0)].into_iter().enumerate() {
                q.oval(x, y, (9.0, 5.5), n as f32 * 47.0, if n % 2 == 0 { rgb(0xe6cf94) } else { rgb(0x8d6a43) });
            }
        }
        (Kind::Bird, 1) => {
            q.line(&[(36.0, 52.0), (50.0, 18.0), (64.0, 56.0)], 3.4, rgb(0x5f8f3e));
            q.oval(62.0, 22.0, (13.0, 6.0), -18.0, rgb(0x6cb04a));
            for (x, y) in [(34.0, 62.0), (66.0, 66.0)] {
                q.dot(x, y, 16.5, rgb(0xd63a5a));
                q.dot(x - 5.0, y - 6.0, 4.0, Color::WHITE.alpha(0.6));
            }
        }
        (Kind::Bird, _) => {
            let half = |r: f32| -> Vec<(f32, f32)> { (0..=16).map(|i| (i as f32 / 16.0 * PI).sin_cos()).map(|(s, c)| (50.0 + c * r, 36.0 + s * r)).collect() };
            q.poly(&half(42.0), rgb(0x3f9b4f));
            q.poly(&half(37.0), rgb(0xe4f3d0));
            q.poly(&half(33.0), rgb(0xef4d5a));
            bits(&[(34.0, 44.0), (50.0, 48.0), (66.0, 44.0), (42.0, 57.0), (58.0, 57.0)], 2.8, INK);
        }
        // The pony has a taste of its own.
        (Kind::Pony, 0) => {
            for (x, y, tilt, col) in [(30.0, 40.0, -14.0, 0x3fbf5a), (70.0, 38.0, 12.0, 0xf0508c), (50.0, 66.0, 0.0, 0xf58a2c)] {
                let q = q.shift(x - 50.0, y - 50.0).turn(tilt, 50.0, 50.0);
                let c = rgb(col);
                for side in [-1.0, 1.0f32] {
                    q.dot(50.0 + side * 8.0, 31.0, 4.5, c);
                    q.line(&[(50.0 + side * 7.0, 50.0), (50.0 + side * 15.0, 48.0)], 7.5, c);
                    q.line(&[(50.0 + side * 6.0, 62.0), (50.0 + side * 10.0, 69.0)], 9.0, c);
                }
                q.oval(50.0, 56.0, (12.0, 13.0), 0.0, c);
                q.dot(50.0, 38.0, 11.0, c);
                q.oval(45.5, 34.0, (3.0, 4.2), 30.0, Color::WHITE.alpha(0.55));
                leaf(q, 50.0, 60.0, 8.5, Color::WHITE.alpha(0.75));
            }
        }
        // A phone that shows one post after the other.
        (Kind::Pony, 1) => {
            let q = q.turn(-10.0, 50.0, 50.0);
            slab(q, (27.0, 8.0, 46.0, 84.0), 9.0, rgb(0x15161d));
            slab(q, (31.0, 15.0, 38.0, 70.0), 4.0, rgb(0xeaf0ff));
            for (y, h, col) in [(18.0, 20.0, 0xf26d6d), (42.0, 20.0, 0x5b8df0), (66.0, 16.0, 0x9a6be0)] {
                slab(q, (34.0, y, 32.0, h - 6.0), 2.5, rgb(col));
                q.line(&[(35.5, y + h - 2.5), (54.0, y + h - 2.5)], 2.2, rgb(0x9aa3ba));
            }
            q.dot(66.0, 70.0, 11.0, rgb(0xff3f5f));
            q.line(&[(66.0, 64.0), (66.0, 71.0)], 3.4, Color::WHITE);
            q.dot(66.0, 75.6, 1.9, Color::WHITE);
        }
        (Kind::Pony, _) => {
            for (x, y, r) in [(20.0, 22.0, 8.0), (30.0, 14.0, 9.5), (42.0, 19.0, 8.0), (31.0, 24.0, 8.0)] {
                q.dot(x, y, r, rgb(0xdfe6f2));
            }
            let q = q.turn(-38.0, 50.0, 50.0);
            q.line(&[(50.0, 14.0), (50.0, 26.0)], 7.0, rgb(0x3a3d4a));
            slab(q, (42.0, 23.0, 16.0, 24.0), 4.0, rgb(0xe0a63a));
            slab(q, (40.0, 44.0, 20.0, 52.0), 6.0, rgb(0x2f9f5a));
            leaf(q, 50.0, 70.0, 11.0, rgb(0xd8f8d0));
            q.dot(50.0, 88.0, 2.4, rgb(0x9dffc0));
        }
    }
}
/// With round corners.
fn slab(q: Pen, (x, y, w, h): (f32, f32, f32, f32), r: f32, col: Color) {
    let points: Vec<_> = (0..20)
        .map(|i| {
            let (s, c) = ((i / 5) as f32 * PI / 2.0 + (i % 5) as f32 * PI / 8.0).sin_cos();
            let (right, below) = (matches!(i / 5, 0 | 3), i / 5 < 2);
            (if right { x + w - r } else { x + r } + c * r, if below { y + h - r } else { y + r } + s * r)
        })
        .collect();
    q.poly(&points, col);
}
/// With five fingers, from its stem.
fn leaf(q: Pen, x: f32, y: f32, r: f32, col: Color) {
    for (d, l) in [(-100.0, 0.6), (-52.0, 0.9), (0.0, 1.1), (52.0, 0.9), (100.0, 0.6f32)] {
        q.turn(d, x, y).oval(x, y - r * l * 0.5, (r * 0.17, r * l * 0.55), 0.0, col);
    }
    q.line(&[(x, y), (x, y + r * 0.5)], r * 0.14, col);
}

/// Up and down again.
fn arch(t: f32) -> f32 {
    (t.clamp(0.0, 1.0) * PI).sin()
}
fn heart(p: &Painter, x: f32, y: f32, r: f32, col: Color) {
    let at = |a: f32, b: f32| (x + a * r, y + b * r);
    p.circle(x - r * 0.48, y - r * 0.3, r * 0.56, col);
    p.circle(x + r * 0.48, y - r * 0.3, r * 0.56, col);
    p.polygon(&[at(-0.98, -0.06), at(0.0, -0.36), at(0.98, -0.06), at(0.0, 1.0)], col);
}
/// In place of the pointer: a white glove that strokes.
fn hand(p: &Painter, (x, y): (f32, f32), strokes: bool, t: f32) {
    let q = Pen::new(p, x - 24.0, y - 20.0, 46.0).turn(-12.0 + if strokes { (t * 14.0).sin() * 9.0 } else { 0.0 }, 52.0, 80.0);
    for (more, col) in [(6.0, INK), (0.0, rgb(0xfdfdff))] {
        for f in [[(38.0, 56.0), (33.0, 22.0)], [(50.0, 52.0), (49.0, 14.0)], [(62.0, 53.0), (65.0, 18.0)], [(71.0, 60.0), (79.0, 32.0)], [(42.0, 70.0), (17.0, 50.0)]] {
            q.line(&f, 11.5 + more, col);
        }
        q.oval(54.0, 65.0, (21.0 + more / 2.0, 20.0 + more / 2.0), 0.0, col);
    }
    for x in [44.0, 56.0, 66.0] {
        q.line(&[(x, 48.0), (x + 0.5, 56.0)], 2.2, INK.alpha(0.35));
    }
    q.line(&[(40.0, 90.0), (68.0, 90.0)], 13.0, INK);
    q.line(&[(40.0, 90.0), (68.0, 90.0)], 8.0, rgb(0x7da2f8));
}
/// The pet on its meadow, and whatever happens there.
fn scene(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let p = &st.pet;
    let now = p.born.elapsed().as_secs_f32();
    let moves = st.cfg.pet.animate;
    let t = if moves { now } else { 0.0 };
    let who = p.home.who;
    ui.p.clip(r);
    meadow(ui.p, r, t, st.now.rem_euclid(86400) / 3600);
    let ground = r.bottom() - 30.0;
    // The tallest one needs room to jump.
    let d = (r.h * if who == Kind::Pony { 0.7 } else { 0.78 }).min(180.0);
    let game = p.game.as_ref().map(|g| (g, g.began.elapsed().as_secs_f32()));

    // The others that are out stand further back. They have the meadow to themselves only when nobody plays.
    if game.is_none() {
        for (i, k) in p.home.out().filter(|k| *k != who).enumerate() {
            let (at, up, z) = [(0.13, 26.0, 0.46), (0.87, 24.0, 0.46), (0.69, 38.0, 0.36)][i % 3];
            let mine = t + 3.7 * (i + 1) as f32;
            let (x, y, d) = (r.x + r.w * at + (mine * 0.35).sin() * 7.0, ground - up, r.h * z);
            let s = Pose { t: mine, blink: if mine % 4.3 > 4.15 { 1.0 } else { 0.0 }, sad: p.home.wish(k).is_some(), tilt: (mine * 0.8).sin() * 4.0, swing: 0.2, ..Default::default() };
            Pen::new(ui.p, 0.0, 0.0, 100.0).oval(x, y + 1.0, (d * 0.36, 4.0), 0.0, Color::BLACK.alpha(0.16));
            let mut q = Pen::new(ui.p, x - d / 2.0, y - d * 0.915, d);
            if at > 0.5 {
                q = q.with([-1.0, 0.0, 0.0, 1.0, 100.0, 0.0]);
            }
            rimmed(q, k, |q| whole(q, k, &s));
            let s = ui.spot(rect(x - d / 2.0, y - d, d, d), k.name(), 14.0, Act::Pet(PetDo::Choose(k)));
            (s.glow, s.tip) = (None, Some(k.name().into()));
        }
    }

    // It strolls to the right, waits, and comes back.
    let u = if moves { p.strolled() % 14.0 } else { 0.0 };
    let (away, dir, walk) = match u {
        0.0..4.0 => (0.0, 1.0, 0.0),
        4.0..6.5 => ((u - 4.0) / 2.5, 1.0, 1.0),
        6.5..11.0 => (1.0, -1.0, 0.0),
        11.0..13.5 => (1.0 - (u - 11.0) / 2.5, -1.0, 1.0),
        _ => (0.0, 1.0, 0.0),
    };
    let stroll = r.cx() - 40.0 + 80.0 * away;
    let held = p.stroked.map_or(9.0, |s| s.elapsed().as_secs_f32()) < 0.7;
    let since = p.doing.1.elapsed().as_secs_f32();
    let eats = matches!(p.doing.0, Doing::Eat(_)) && since < EATING && game.is_none();
    let blink = if (t * 1.0) % 3.7 > 3.55 { 1.0 } else { 0.0 };
    let talks = p.says.as_ref().is_some_and(|s| s.1.saturating_duration_since(std::time::Instant::now()).as_secs_f32() > 4.0);
    let mut s = Pose {
        t: now,
        blink,
        joy: held || p.doing.0 == Doing::Joy && since < 1.2,
        red: p.red_eyes(),
        sad: p.home.wants().is_some(),
        mouth: 0.0,
        tilt: (t * 0.9).sin() * 3.0,
        swing: if p.home.content() { 0.5 } else { 0.12 },
        walk: 0.0,
    };
    if !moves {
        s.t = 0.0;
    }
    let (mut x, mut face_to, mut up) = (stroll, dir, 0.0);
    if let Some((g, secs)) = &game {
        // It takes its place on the left; everything comes from the right.
        let there = (secs / 0.35).min(1.0);
        (x, face_to) = (stroll + (r.x + r.w * 0.34 - stroll) * there, 1.0);
        s.t = now;
        s.swing = 0.6;
        s.sad = false;
        s.walk = if who == Kind::Pony { 1.0 } else { 0.0 };
        if let Some((at, hit)) = g.pressed {
            let v = (secs - at) / 0.75;
            if v < 1.0 {
                let how = if hit { 1.0 } else { 0.55 };
                up = arch(v) * how * if who == Kind::Pony { 46.0 } else { 32.0 };
                x += arch(v) * if who == Kind::Cat { 26.0 } else { 0.0 };
                s.walk = 0.0;
                (s.joy, s.sad) = (hit, !hit);
                s.mouth = arch(v);
                s.swing = 1.0;
            }
        }
    } else if eats || held || p.paw.is_some() || matches!(p.doing.0, Doing::Shake) && since < 0.9 {
        // It stays where it is looked after.
        if eats {
            (x, face_to) = (r.cx(), 1.0);
        }
        s.t = now;
        if eats {
            s.mouth = (since * 9.0).sin().abs() * 0.8;
            s.tilt = 8.0 + (since * 9.0).sin() * 3.0;
        } else if held {
            s.tilt = (now * 5.0).sin() * 6.0;
            s.swing = 0.9;
        } else if since < 0.9 && p.doing.0 == Doing::Shake {
            s.tilt = (since * 24.0).sin() * 13.0 * (1.0 - since / 0.9);
        }
    } else {
        s.walk = walk;
    }
    if talks && s.mouth == 0.0 {
        s.mouth = (now * 13.0).sin().abs() * 0.55;
    }
    let far = 1.0 - up / 130.0;
    Pen::new(ui.p, 0.0, 0.0, 100.0).oval(x, ground + 1.0, (d * 0.36 * far, 6.5 * far), 0.0, Color::BLACK.alpha(0.2 * far));
    let mut q = Pen::new(ui.p, x - d / 2.0, ground - d * 0.915 - up, d);
    if face_to < 0.0 {
        q = q.with([-1.0, 0.0, 0.0, 1.0, 100.0, 0.0]);
    }
    if game.is_some() && up > 0.0 && who == Kind::Pony {
        q = q.turn(-9.0 * (up / 46.0), 45.0, 60.0);
    }
    rimmed(q, who, |q| whole(q, who, &s));
    if let (Doing::Eat(i), true) = (p.doing.0, eats) {
        // It gets smaller with every bite.
        let left = 1.0 - since / EATING;
        // Nobody bites into a phone or a pen.
        let keeps = who == Kind::Pony && i > 0;
        let z = 52.0 * if keeps { 1.0 } else { 0.35 + 0.65 * (left * 4.0).ceil() / 4.0 };
        let y = if keeps { ground - d * 0.36 } else { ground - z * 0.86 };
        meal(Pen::new(ui.p, x + d * 0.46 - z / 2.0, y, z), who, i);
        if keeps && i == 2 {
            for n in 0..7 {
                let v = since * 0.9 - n as f32 * 0.22;
                if (0.0..1.0).contains(&v) {
                    let sway = (v * 6.0 + n as f32).sin() * 9.0;
                    ui.p.circle(x + d * 0.3 + v * 34.0 + sway, ground - d * 0.62 - v * 70.0, 7.0 + 15.0 * v, Color::WHITE.alpha(0.75 * (1.0 - v)));
                }
            }
        }
    }
    if let Some((g, secs)) = &game {
        if let Some((n, u)) = Game::round(*secs) {
            toy(ui.p, r, &g.game, (x, ground, d), (n, u), *secs);
            timing(ui, r, &g.game, (n, u));
        }
        ui.p.fill(rect(r.x + 8.0, r.y + 8.0, 65.0, 20.0), 10.0, Color::BLACK.alpha(0.4));
        for (i, h) in g.game.hits.iter().enumerate() {
            let col = match h {
                Some(true) => rgb(0x5fd07a),
                Some(false) => rgb(0xe0605a),
                None => Color::WHITE.alpha(0.45),
            };
            ui.p.circle(r.x + 18.0 + i as f32 * 15.0, r.y + 18.0, 5.0, col);
        }
    }
    for (at, pop) in &p.pops {
        if let Pop::Heart(h) = pop {
            let v = (at.elapsed().as_secs_f32() / POP).min(1.0);
            heart(ui.p, x + (h - 0.5) * d * 0.7 + (v * 7.0).sin() * 5.0, ground - d * 0.62 - up - 50.0 * v, 9.0 * (0.6 + 0.4 * v), rgb(0xff5d7a).alpha(1.0 - v.powi(2)));
        }
    }
    if let Some((words, _)) = &p.says {
        let w = ui.p.measure(words, 13.0, 600).ceil() + 26.0;
        let top = (ground - d * 0.94 - up - 34.0).max(r.y + 8.0);
        let bx = (x + face_to * d * 0.2 - w / 2.0).clamp(r.x + 8.0, (r.right() - w - 8.0).max(r.x + 8.0));
        let b = rect(bx, top, w, 30.0);
        let tip = (x + face_to * d * 0.2).clamp(b.x + 18.0, b.right() - 18.0);
        ui.p.polygon(&[(tip - 7.0, b.bottom() - 2.0), (tip + 7.0, b.bottom() - 2.0), (tip, b.bottom() + 8.0)], Color::WHITE);
        ui.p.fill(b, 15.0, Color::WHITE);
        ui.center(words, b, 13.0, 600, INK);
    }
    ui.p.unclip();
    ui.p.stroke(r, 18.0, 1.0, c.line);
    if let (Some(at), None) = (p.paw, &game) {
        hand(ui.p, at, held, now);
    }
    if game.is_some() {
        ui.spot(r, tr("Now!"), 18.0, Act::Pet(PetDo::Press)).glow = None;
    } else {
        let s = ui.spot(rect(x - d / 2.0, ground - d * 0.95, d, d), tr("Rub from side to side"), 18.0, Act::Slide(Slide::Rub));
        (s.role, s.glow, s.value) = (Role::Slider, None, 0.5);
    }
}
/// The sky of this hour, hills and grass.
fn meadow(p: &mut Painter, r: Rect, t: f32, hour: i64) {
    let (top, low, hills, grass) = match hour {
        7..=17 => (0x6db9ee, 0xc9ecfb, 0x8fce8a, 0x6fbb62),
        5..=6 | 18..=20 => (0x6a6bb8, 0xf7b48c, 0x7f9f78, 0x5f8f58),
        _ => (0x141a3c, 0x33406f, 0x2f4d4c, 0x27443a),
    };
    p.fill_gradient(r, 18.0, &[(0.0, rgb(top)), (1.0, rgb(low))], false);
    let (sx, sy) = (r.right() - 48.0, r.y + 40.0);
    if (7..=20).contains(&hour) || (5..=6).contains(&hour) {
        p.circle(sx, sy, 27.0, rgb(0xfff2b0).alpha(0.35));
        p.circle(sx, sy, 18.0, rgb(0xffe27a));
        for (n, y) in [(0.0, 34.0), (1.0, 62.0)] {
            let x = r.x - 70.0 + (t * (5.0 + n * 3.0) + n * 190.0 + 90.0) % (r.w + 140.0);
            for (dx, dy, q) in [(0.0, 0.0, 14.0), (16.0, -6.0, 17.0), (34.0, 0.0, 13.0)] {
                p.circle(x + dx, r.y + y + dy, q, Color::WHITE.alpha(0.6));
            }
        }
    } else {
        for i in 0..22 {
            let (x, y) = (0.04 + (i * 71 % 97) as f32 / 105.0, (i * 37 % 53) as f32 / 53.0);
            p.circle(r.x + x * r.w, r.y + 6.0 + y * r.h * 0.5, 1.2, Color::WHITE.alpha(0.55 + 0.4 * (t * 1.5 + i as f32).sin()));
        }
        p.circle(sx, sy, 17.0, rgb(0xf5f0d5));
        p.circle(sx + 7.0, sy - 5.0, 14.0, rgb(0x1b2247));
    }
    let y = r.bottom();
    // The lowest strip is painted by itself, for it has round corners.
    p.clip(rect(r.x, r.y, r.w, r.h - 20.0));
    let far = |points: &[(f32, f32)], c: u32| p.shape(&points.iter().map(|q| (r.x + q.0 * r.w, y - q.1)).collect::<Vec<_>>(), rgb(c));
    far(&[(-0.1, 40.0), (0.18, 88.0), (0.45, 52.0), (0.75, 92.0), (1.1, 46.0), (1.1, -40.0), (-0.1, -40.0)], hills);
    far(&[(-0.1, 44.0), (0.3, 50.0), (0.7, 45.0), (1.1, 51.0), (1.1, -60.0), (-0.1, -60.0)], grass);
    p.unclip();
    p.fill(rect(r.x, y - 40.0, r.w, 40.0), 18.0, rgb(grass));
    for i in 0..9 {
        let x = r.x + (i as f32 + 0.4) / 9.0 * r.w;
        let g = y - 14.0 - (i * 5 % 9) as f32;
        let w = (t * 1.6 + i as f32).sin() * 1.6;
        p.line(&[(x, g + 7.0), (x - 3.0 + w, g)], 1.8, rgb(hills));
        p.line(&[(x, g + 7.0), (x + 3.0 + w, g - 2.0)], 1.8, rgb(hills));
    }
}
/// What comes along in round `n`, of which `u` is over.
fn toy(p: &Painter, r: Rect, g: &Game, (x, ground, d): (f32, f32, f32), (n, u): (usize, f32), secs: f32) {
    let nose = x + d * 0.42;
    let (moment, slack) = (g.moments()[0], SLACK[n]);
    let left = (moment - u) / moment;
    let at = nose + left * (r.right() + 30.0 - nose);
    let caught = g.hits[n] == Some(true);
    match g.who {
        Kind::Dog => {
            let (bx, by) = if caught && u > moment - slack {
                // In its mouth, until the next one.
                (x + d * 0.25, ground - d * 0.42 - arch((u - moment + slack) / 0.36) * 30.0)
            } else {
                (at, ground - 10.0 - (left.max(0.0) * PI).sin() * 90.0 - (d * 0.5 * (1.0 - left.abs() * 3.0)).max(0.0))
            };
            p.circle(bx, by, 9.5, rgb(0xd6e84a));
            p.arc(bx - 9.0, by, 8.0, 1.6, 0.1, 0.4, Color::WHITE);
            p.arc(bx + 9.0, by, 8.0, 1.6, 0.6, 0.9, Color::WHITE);
        }
        Kind::Cat => {
            if !caught {
                let bx = at + (secs * 13.0).sin() * 7.0;
                let by = ground + 6.0 + (secs * 9.0).cos() * 4.0;
                p.circle(bx, by, 12.0, rgb(0xff3b30).alpha(0.3));
                p.circle(bx, by, 5.5, rgb(0xff3b30));
            }
        }
        Kind::Bird => {
            for (i, m) in g.moments().iter().enumerate() {
                // Those that were sung rise into the sky.
                let sung = g.got[n] > i;
                let at = nose + (m - u) / 0.6 * (r.right() + 30.0 - nose);
                let y = ground - d * (0.56 + 0.14 * i as f32) + (secs * 4.0 + i as f32).sin() * 7.0 - if sung { (u - m).max(0.0) * 180.0 } else { 0.0 };
                note(p, at, y, if sung { 1.35 } else { 1.0 }, rgb([0xe8516f, 0x4f7fe0, 0x9a5fd8, 0x2f9f72][(n + i * 2) % 4]));
            }
        }
        Kind::Pony => {
            // One that was run into falls over.
            let bx = x + d * 0.12 + left * (r.right() + 30.0 - x);
            let fall = if caught || u < moment + slack { 0.0 } else { ((u - moment - slack) / 0.12).min(1.0) * 80.0 };
            let q = Pen { p, m: [1.0, 0.0, 0.0, 1.0, bx, ground + 4.0], flat: None }.turn(fall, 0.0, 0.0);
            for dx in [-13.0, 13.0] {
                q.line(&[(dx, 0.0), (dx, -40.0)], 5.0, rgb(0x8d5a34));
            }
            for (n, dy) in [-12.0, -23.0, -34.0].into_iter().enumerate() {
                q.line(&[(-17.0, dy), (17.0, dy)], 5.0, if n % 2 == 0 { rgb(0xe0504a) } else { Color::WHITE });
            }
        }
    }
}
/// A dot runs along a line; click while it is in a bright part.
fn timing(ui: &mut Ui, r: Rect, g: &Game, (n, u): (usize, f32)) {
    let b = rect(r.x + 24.0, r.bottom() - 15.0, r.w - 48.0, 6.0);
    ui.p.fill(b, 3.0, Color::BLACK.alpha(0.35));
    for (i, m) in g.moments().iter().enumerate() {
        let good = if g.got[n] > i {
            rgb(0x5fd07a)
        } else if g.hits[n] == Some(false) {
            rgb(0xe0605a)
        } else {
            rgb(0xffcf4d)
        };
        ui.p.fill(rect(b.x + b.w * (m - SLACK[n]), b.y - 1.0, b.w * SLACK[n] * 2.0, 8.0), 4.0, good);
    }
    ui.p.circle(b.x + b.w * u, b.cy(), 6.5, Color::WHITE);
}
/// A note to sing.
fn note(p: &Painter, x: f32, y: f32, z: f32, col: Color) {
    let q = Pen { p, m: [z, 0.0, 0.0, z, x, y], flat: None };
    q.oval(0.0, 0.0, (8.0, 6.0), -20.0, col);
    q.line(&[(7.0, -2.0), (7.0, -28.0)], 2.8, col);
    q.line(&[(7.0, -28.0), (13.0, -21.0), (14.0, -14.0)], 3.2, col);
}
