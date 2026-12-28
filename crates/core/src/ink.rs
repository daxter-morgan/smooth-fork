//! A drawing that chooses cards. What counts is how it was drawn: the number of strokes, their lengths, the size
//! of it all, its slant, its turns and corners, the time it took. These become one number, and that number says
//! which order of cards it is, whatever deck they are from. The same traits always give the same cards.

/// More points than that nobody draws by hand.
const MOST: usize = 6000;
/// Less than that is a slip of the mouse.
const LEAST: f32 = 60.0;
/// A turn as sharp as this is a corner, in degrees.
const CORNER: f32 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    /// Milliseconds since the drawing began.
    pub at: u32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ink {
    pub strokes: Vec<Vec<Point>>,
}
/// What is measured, in whole numbers: lengths in tenths, angles in degrees, times in milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Traits {
    pub lengths: Vec<u64>,
    pub width: u64,
    pub height: u64,
    /// Where on the canvas it is.
    pub left: u64,
    pub top: u64,
    /// How much was drawn in each of eight directions: the slant of the hand.
    pub slant: [u64; 8],
    pub turns: u64,
    pub corners: u64,
    /// With the button down, and between the strokes.
    pub drawing: u64,
    pub pauses: u64,
}

fn apart(a: &Point, b: &Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}
fn tenths(x: f32) -> u64 {
    (x.max(0.0) * 10.0).round() as u64
}

impl Ink {
    pub fn begin(&mut self, p: Point) {
        if self.points() < MOST {
            self.strokes.push(vec![p]);
        }
    }
    /// The pointer went on to here. Whether that changed anything.
    pub fn go(&mut self, p: Point) -> bool {
        let full = self.points() >= MOST;
        let Some(s) = self.strokes.last_mut().filter(|_| !full) else { return false };
        let far = s.last().is_some_and(|l| apart(l, &p) >= 1.0);
        if far {
            s.push(p);
        }
        far
    }
    fn points(&self) -> usize {
        self.strokes.iter().map(Vec::len).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
    }
    /// Whether there is enough of it to choose by.
    pub fn enough(&self) -> bool {
        self.strokes.iter().flat_map(|s| s.windows(2)).map(|w| apart(&w[0], &w[1])).sum::<f32>() >= LEAST
    }
    pub fn traits(&self) -> Traits {
        let mut t = Traits::default();
        let (mut least, mut most) = ((f32::MAX, f32::MAX), (0.0f32, 0.0f32));
        let (mut slant, mut turns) = ([0.0f32; 8], 0.0f32);
        let mut lifted: Option<u32> = None;
        for s in &self.strokes {
            for p in s {
                least = (least.0.min(p.x), least.1.min(p.y));
                most = (most.0.max(p.x), most.1.max(p.y));
            }
            let mut before: Option<f32> = None;
            let mut length = 0.0;
            for w in s.windows(2) {
                let d = apart(&w[0], &w[1]);
                let to = (w[1].y - w[0].y).atan2(w[1].x - w[0].x).to_degrees().rem_euclid(360.0);
                length += d;
                slant[(to / 45.0) as usize % 8] += d;
                if let Some(b) = before {
                    let by = ((to - b + 540.0).rem_euclid(360.0) - 180.0).abs();
                    turns += by;
                    t.corners += (by >= CORNER) as u64;
                }
                before = Some(to);
            }
            t.lengths.push(tenths(length));
            if let (Some(a), Some(b)) = (s.first(), s.last()) {
                t.drawing += b.at.saturating_sub(a.at) as u64;
                t.pauses += lifted.map_or(0, |l| a.at.saturating_sub(l)) as u64;
                lifted = Some(b.at);
            }
        }
        if !self.is_empty() {
            (t.left, t.top) = (tenths(least.0), tenths(least.1));
            (t.width, t.height) = (tenths(most.0 - least.0), tenths(most.1 - least.1));
        }
        (t.slant, t.turns) = (slant.map(tenths), turns.round() as u64);
        t
    }
}
impl Traits {
    /// All of them in one number. A trait that differs by one gives quite another.
    pub fn seed(&self) -> u64 {
        let rest = [self.width, self.height, self.left, self.top, self.turns, self.corners, self.drawing, self.pauses];
        let all = [self.lengths.len() as u64].into_iter().chain(self.lengths.iter().copied()).chain(self.slant).chain(rest);
        all.fold(0x9e37_79b9_7f4a_7c15, |h, x| {
            // splitmix64
            let mut z = (h ^ x).wrapping_add(0x9e37_79b9_7f4a_7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        })
    }
}

/// `k` cards out of `n` in an order, and which one of all such orders that is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pull {
    pub cards: Vec<usize>,
    /// From 1 to `of`.
    pub number: u64,
    pub of: u64,
}
/// Every order of cards has its number, and the seed is taken around them. With one card more the first ones stay.
pub fn pull(seed: u64, n: usize, k: usize) -> Pull {
    let mut left: Vec<usize> = (0..n).collect();
    let (mut rest, mut of, mut number) = (seed, 1u64, 0u64);
    let mut cards = vec![];
    for _ in 0..k.min(n) {
        let m = left.len() as u64;
        let i = rest % m;
        rest /= m;
        number += i * of;
        of *= m;
        cards.push(left.remove(i as usize));
    }
    Pull { cards, number: number + 1, of }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(ink: &mut Ink, from: (f32, f32), by: (f32, f32), steps: u32, at: u32) {
        ink.begin(Point { x: from.0, y: from.1, at });
        for i in 1..=steps {
            ink.go(Point { x: from.0 + by.0 * i as f32, y: from.1 + by.1 * i as f32, at: at + i * 10 });
        }
    }
    #[test]
    fn a_drawing_is_measured() {
        let mut ink = Ink::default();
        assert!(!ink.enough() && ink.is_empty());
        line(&mut ink, (10.0, 20.0), (5.0, 0.0), 10, 0);
        assert!(!ink.enough(), "50 is too little");
        line(&mut ink, (60.0, 20.0), (0.0, 3.0), 10, 300);
        assert!(ink.enough());
        let t = ink.traits();
        assert_eq!((t.lengths, t.width, t.height, t.left, t.top), (vec![500, 300], 500, 300, 100, 200));
        assert_eq!((t.slant[0], t.slant[2], t.turns, t.corners, t.drawing, t.pauses), (500, 300, 0, 0, 200, 200));
        // The same way without lifting the pen has a corner instead of a pause.
        let mut one = Ink::default();
        line(&mut one, (10.0, 20.0), (5.0, 0.0), 10, 0);
        (1..=10).for_each(|i| _ = one.go(Point { x: 60.0, y: 20.0 + 3.0 * i as f32, at: 100 + i * 10 }));
        let t = one.traits();
        assert_eq!((t.lengths, t.turns, t.corners, t.pauses), (vec![800], 90, 1, 0));
        assert!(!one.go(Point { x: 60.2, y: 50.0, at: 900 }), "a hand that rests draws nothing");
    }
    #[test]
    fn every_trait_counts() {
        let mut ink = Ink::default();
        line(&mut ink, (10.0, 20.0), (5.0, 1.0), 30, 0);
        let t = ink.traits();
        assert_eq!(t.seed(), ink.clone().traits().seed(), "the same drawing, the same cards");
        let mut others = vec![t.clone(); 9];
        others[0].lengths[0] += 1;
        others[1].lengths.push(0);
        others[2].width += 1;
        others[3].height += 1;
        others[4].left += 1;
        others[5].slant[3] += 1;
        others[6].turns += 1;
        others[7].corners += 1;
        others[8].drawing += 1;
        let seeds: std::collections::HashSet<u64> = others.iter().chain([&t]).map(Traits::seed).collect();
        assert_eq!(seeds.len(), 10);
    }
    #[test]
    fn every_order_has_one_number() {
        for (n, k) in [(1, 1), (5, 1), (6, 2), (7, 3), (2, 3)] {
            let of = pull(0, n, k).of;
            assert_eq!(of, (0..k.min(n)).map(|i| (n - i) as u64).product::<u64>());
            let all: std::collections::HashSet<_> = (0..of).map(|s| pull(s, n, k)).collect::<Vec<_>>().into_iter().map(|p| (p.cards, p.number)).collect();
            assert_eq!(all.len() as u64, of, "{k} of {n}");
        }
        assert_eq!(pull(u64::MAX, 0, 3).cards, Vec::<usize>::new());
        let (one, three) = (pull(987_654_321, 78, 1), pull(987_654_321, 78, 3));
        assert_eq!((one.cards[0], three.cards.len(), three.of), (three.cards[0], 3, 78 * 77 * 76));
    }
    #[test]
    fn drawings_choose_fairly() {
        // Lines that hardly differ, as somebody would draw them who tries to get the same again.
        let mut hits = [0u32; 78];
        for i in 0..7800u32 {
            let mut ink = Ink::default();
            line(&mut ink, (10.0 + (i % 40) as f32 * 0.1, 20.0 + (i / 40 % 20) as f32 * 0.1), (5.0, 1.0), 20, 0);
            ink.go(Point { x: 200.0, y: 60.0, at: 220 + i / 800 });
            hits[pull(ink.traits().seed(), 78, 1).cards[0]] += 1;
        }
        assert!(hits.iter().all(|h| (55..150).contains(h)), "{hits:?}");
    }
}
