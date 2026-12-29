//! Plays moving GIF pictures, one frame after the other. They come from anywhere, so nothing in a file is
//! believed: whatever is cut off or makes no sense ends the picture, and never the program.

/// More points than this are not a picture to look at but an attempt to fill the memory.
const LARGEST: usize = 9_000_000;
const MOST: usize = 3000;

struct Frame {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    /// In milliseconds.
    delay: u32,
    /// What becomes of it before the next one: 2 is to clear its place, 3 to bring back what was there.
    after: u8,
    clear: Option<u8>,
    /// Where its colours are, and how many.
    colors: (usize, usize),
    interlaced: bool,
    data: usize,
}

pub struct Reel {
    bytes: Vec<u8>,
    pub w: usize,
    pub h: usize,
    frames: Vec<Frame>,
    /// Premultiplied BGRA.
    canvas: Vec<u8>,
    before: Option<Vec<u8>>,
    next: usize,
}

pub fn is_gif(b: &[u8]) -> bool {
    b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")
}

struct Reader<'a>(&'a [u8], usize);
impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        self.1 += 1;
        self.0.get(self.1 - 1).copied()
    }
    fn u16(&mut self) -> Option<usize> {
        Some(self.u8()? as usize | (self.u8()? as usize) << 8)
    }
    /// A table of so many colours as the flags say.
    fn colors(&mut self, flags: u8) -> Option<(usize, usize)> {
        let (at, n) = (self.1, 2 << (flags & 7));
        self.1 += n * 3;
        (self.1 <= self.0.len()).then_some((at, n))
    }
    fn skip_blocks(&mut self) -> Option<()> {
        loop {
            match self.u8()? {
                0 => return Some(()),
                n => self.1 += n as usize,
            }
        }
    }
}

impl Reel {
    pub fn open(bytes: Vec<u8>) -> Option<Reel> {
        if !is_gif(&bytes) {
            return None;
        }
        let mut r = Reader(&bytes, 6);
        let (w, h, flags) = (r.u16()?, r.u16()?, r.u8()?);
        r.1 += 2;
        if w == 0 || h == 0 || w * h > LARGEST {
            return None;
        }
        let common = if flags & 0x80 != 0 { r.colors(flags)? } else { (0, 0) };
        let mut frames = vec![];
        // A file that ends too early is played as far as it goes.
        let _ = Self::scan(&mut r, common, &mut frames);
        if frames.is_empty() {
            return None;
        }
        Some(Reel { w, h, canvas: vec![0; w * h * 4], frames, bytes, before: None, next: 0 })
    }
    fn scan(r: &mut Reader, common: (usize, usize), frames: &mut Vec<Frame>) -> Option<()> {
        let (mut delay, mut after, mut clear) = (100, 0, None);
        while frames.len() < MOST {
            match r.u8()? {
                0x21 => {
                    if r.u8()? == 0xf9 && r.0.get(r.1) == Some(&4) {
                        r.1 += 1;
                        let (flags, time, color) = (r.u8()?, r.u16()?, r.u8()?);
                        // Browsers do not take shorter ones at their word either.
                        delay = if time < 2 { 100 } else { time as u32 * 10 };
                        after = flags >> 2 & 7;
                        clear = (flags & 1 != 0).then_some(color);
                    }
                    r.skip_blocks()?;
                }
                0x2c => {
                    let (x, y, w, h, flags) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?, r.u8()?);
                    let colors = if flags & 0x80 != 0 { r.colors(flags)? } else { common };
                    let data = r.1;
                    r.u8()?;
                    // One that is cut off is painted as far as it is there.
                    let whole = r.skip_blocks();
                    if w * h <= LARGEST {
                        frames.push(Frame { x, y, w, h, delay, after, clear, colors, interlaced: flags & 0x40 != 0, data });
                    }
                    (delay, after, clear) = (100, 0, None);
                    whole?;
                }
                0x3b => return Some(()),
                _ => return None,
            }
        }
        Some(())
    }
    pub fn count(&self) -> usize {
        self.frames.len()
    }
    pub fn canvas(&self) -> &[u8] {
        &self.canvas
    }
    /// Paint the next frame, after the last one the first again. Which one it was, and for how many milliseconds it stays.
    pub fn advance(&mut self) -> (usize, u32) {
        let i = self.next;
        self.next = (i + 1) % self.frames.len();
        if i == 0 {
            self.canvas.fill(0);
            self.before = None;
        } else {
            let was = &self.frames[i - 1];
            match (was.after, self.before.take()) {
                (3, Some(b)) => self.canvas = b,
                (2, _) => {
                    for y in was.y..(was.y + was.h).min(self.h) {
                        let (from, to) = (was.x.min(self.w), (was.x + was.w).min(self.w));
                        self.canvas[(y * self.w + from) * 4..(y * self.w + to) * 4].fill(0);
                    }
                }
                _ => {}
            }
        }
        let f = &self.frames[i];
        if f.after == 3 {
            self.before = Some(self.canvas.clone());
        }
        let points = unpack(&self.bytes, f.data, f.w * f.h);
        for (n, row) in points.chunks(f.w.max(1)).enumerate() {
            let y = f.y + if f.interlaced { interlaced(n, f.h) } else { n };
            if y >= self.h {
                continue;
            }
            for (x, &p) in row.iter().enumerate().take(self.w.saturating_sub(f.x)) {
                if Some(p) == f.clear || p as usize >= f.colors.1 {
                    continue;
                }
                let c = f.colors.0 + p as usize * 3;
                let to = (y * self.w + f.x + x) * 4;
                self.canvas[to..to + 4].copy_from_slice(&[self.bytes[c + 2], self.bytes[c + 1], self.bytes[c], 255]);
            }
        }
        (i, f.delay)
    }
}

/// Where the row that comes at this place belongs: every eighth first, then those between.
fn interlaced(mut n: usize, h: usize) -> usize {
    for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
        let rows = h.saturating_sub(start).div_ceil(step);
        if n < rows {
            return start + n * step;
        }
        n -= rows;
    }
    h
}

/// LZW, as far as it can be followed.
fn unpack(b: &[u8], mut at: usize, want: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(want);
    let Some(min @ 1..=8) = b.get(at).copied() else { return out };
    at += 1;
    let clear = 1usize << min;
    let end = clear + 1;
    // What a code stands for: another one, and a point after it.
    let (mut prefix, mut suffix) = ([0u16; 4096], [0u8; 4096]);
    let (mut size, mut next) = (min as u32 + 1, end + 1);
    let (mut last, mut first) = (None::<usize>, 0u8);
    let (mut bits, mut have) = (0u32, 0u32);
    let mut turned = Vec::with_capacity(4096);
    while let Some(n) = b.get(at).copied().filter(|n| *n > 0) {
        let block = &b[(at + 1).min(b.len())..(at + 1 + n as usize).min(b.len())];
        at += 1 + n as usize;
        for x in block {
            bits |= (*x as u32) << have;
            have += 8;
            while have >= size {
                let code = (bits & ((1 << size) - 1)) as usize;
                bits >>= size;
                have -= size;
                if code == clear {
                    (size, next, last) = (min as u32 + 1, end + 1, None);
                    continue;
                }
                if code == end {
                    return out;
                }
                let Some(was) = last else {
                    if code > end {
                        return out;
                    }
                    first = code as u8;
                    out.push(first);
                    last = Some(code);
                    continue;
                };
                let mut c = code;
                if code >= next {
                    if code > next {
                        return out;
                    }
                    // The one that is only just coming into being.
                    turned.push(first);
                    c = was;
                }
                while c > end {
                    turned.push(suffix[c]);
                    c = prefix[c] as usize;
                }
                first = c as u8;
                out.push(first);
                out.extend(turned.drain(..).rev());
                if next < 4096 {
                    (prefix[next], suffix[next]) = (was as u16, first);
                    next += 1;
                    if next == 1 << size && size < 12 {
                        size += 1;
                    }
                }
                last = Some(code);
                if out.len() >= want {
                    out.truncate(want);
                    return out;
                }
            }
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The points of a frame, each as a code of its own.
    fn packed(points: &[u8]) -> Vec<u8> {
        let (mut bits, mut have, mut out) = (0u32, 0, vec![]);
        let mut put = |code: u32| {
            bits |= code << have;
            have += 3;
            while have >= 8 {
                out.push(bits as u8);
                bits >>= 8;
                have -= 8;
            }
        };
        // Beginning anew after every two keeps the codes at three bits.
        for two in points.chunks(2) {
            put(4);
            two.iter().for_each(|p| put(*p as u32));
        }
        put(5);
        put(0);
        put(0);
        let mut v = vec![2, out.len() as u8];
        v.extend(out);
        v.push(0);
        v
    }
    /// Red, green, blue and a fourth colour that is not painted; two by two, and then a point of its own.
    fn sample(after: u8) -> Vec<u8> {
        let mut b = b"GIF89a".to_vec();
        b.extend([2, 0, 2, 0, 0x81, 0, 0]);
        b.extend([255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9]);
        b.extend([0x21, 0xf9, 4, after << 2 | 1, 5, 0, 3, 0]);
        b.extend([0x2c, 0, 0, 0, 0, 2, 0, 2, 0, 0]);
        b.extend(packed(&[0, 1, 2, 3]));
        b.extend([0x21, 0xf9, 4, 0, 0, 0, 0, 0]);
        b.extend([0x2c, 1, 0, 1, 0, 1, 0, 1, 0, 0]);
        b.extend(packed(&[0]));
        b.push(0x3b);
        b
    }
    const RED: [u8; 4] = [0, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [255, 0, 0, 255];
    const NONE: [u8; 4] = [0; 4];

    #[test]
    fn frames_follow_each_other_and_begin_again() {
        for (after, second) in [(1, [RED, GREEN, BLUE, RED]), (2, [NONE, NONE, NONE, RED]), (3, [NONE, NONE, NONE, RED])] {
            let mut r = Reel::open(sample(after)).unwrap();
            assert_eq!((r.w, r.h, r.count()), (2, 2, 2));
            for _ in 0..2 {
                assert_eq!(r.advance(), (0, 50));
                assert_eq!(r.canvas(), [RED, GREEN, BLUE, NONE].concat());
                assert_eq!(r.advance(), (1, 100), "no delay is a tenth of a second");
                assert_eq!(r.canvas(), second.concat(), "{after}");
            }
        }
    }
    #[test]
    fn nonsense_does_no_harm() {
        let good = sample(3);
        for n in 0..good.len() {
            // Cut off anywhere, or with any byte turned around.
            let mut bad = good.clone();
            bad[n] ^= 0xff;
            for b in [good[..n].to_vec(), bad] {
                if let Some(mut r) = Reel::open(b) {
                    (0..5).for_each(|_| _ = r.advance());
                }
            }
        }
        let mut huge = good;
        huge[6..10].fill(255);
        assert!(Reel::open(huge).is_none());
    }
    #[test]
    fn rows_that_come_mixed_up_are_sorted() {
        let mut all: Vec<_> = (0..11).map(|n| interlaced(n, 11)).collect();
        assert_eq!(all, [0, 8, 4, 2, 6, 10, 1, 3, 5, 7, 9]);
        all.sort();
        assert_eq!(all, (0..11).collect::<Vec<_>>());
    }
    #[test]
    fn repeated_points_are_unpacked() {
        // 1 1 1 1 1 1 as the codes 4, 1, 6, 7, 5: each made from the one before while it is read.
        let codes = [(4u32, 3), (1, 3), (6, 3), (7, 3), (5, 4)];
        let (mut bits, mut have) = (0u32, 0);
        for (c, n) in codes {
            bits |= c << have;
            have += n;
        }
        let b = [vec![2, 2], bits.to_le_bytes()[..2].to_vec(), vec![0]].concat();
        assert_eq!(unpack(&b, 0, 6), [1; 6]);
    }
}
