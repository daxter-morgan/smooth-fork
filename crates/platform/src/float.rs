//! Pictures that stand on the screen, above everything else, and that no click ever reaches. Only while one is being
//! moved does it take the mouse. All of them live on a thread of their own, so whatever they do holds up nobody.
use crate::image::Pixels;
use crate::util::{cursor, hwnd, id};
use crate::Post;
use smooth_core::gif::Reel;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Show {
    pub id: u32,
    /// A GIF, or any other picture Windows can read.
    pub bytes: Vec<u8>,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    /// How much of it is seen, in percent.
    pub fade: u8,
    /// Whether it can be moved right away.
    pub loose: bool,
}
pub enum Cmd {
    Put(Show),
    Loose(u32, bool),
    Fade(u32, u8),
    Remove(u32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Where it is now, and how wide.
    Placed(u32, i32, i32, i32),
    /// It lets clicks through again.
    Fixed(u32),
    Failed(u32),
}

/// Whoever forgets to fix one finds that it has fixed itself.
const PATIENCE: Duration = Duration::from_secs(12);
const SMALLEST: i32 = 48;
const LARGEST: i32 = 1200;
/// Frames that are ready to be shown are kept if all of them fit in here.
const ROOM: usize = 48 << 20;
/// The corner that changes the size.
const CORNER: i32 = 22;
const CLASS: PCWSTR = w!("SmoothFloat");

pub struct Floats {
    to: Sender<Cmd>,
    thread: Arc<AtomicU32>,
}
impl Floats {
    pub fn start(post: Post<Event>) -> Floats {
        let (to, from) = channel();
        let thread = Arc::new(AtomicU32::new(0));
        let me = thread.clone();
        crate::util::thread("float", move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            // From here on there is a queue that can be written to.
            let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
            me.store(GetCurrentThreadId(), SeqCst);
            live(from, post);
        });
        Floats { to, thread }
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.to.send(c);
        let t = self.thread.load(SeqCst);
        if t != 0 {
            unsafe {
                let _ = PostThreadMessageW(t, WM_NULL, WPARAM(0), LPARAM(0));
            }
        }
    }
}

thread_local! {
    /// What the windows were told: which, the message, and the turn of the wheel.
    static TOLD: RefCell<Vec<(isize, u32, i32)>> = const { RefCell::new(vec![]) };
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_MOUSEMOVE | WM_CAPTURECHANGED | WM_MOUSEWHEEL | WM_DISPLAYCHANGE => {
                TOLD.with_borrow_mut(|t| t.push((id(h), m, (w.0 >> 16) as i16 as i32)));
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR => {
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                let (x, y) = cursor();
                let shape = if in_corner(x - r.left, y - r.top, r.right - r.left, r.bottom - r.top) { IDC_SIZENWSE } else { IDC_SIZEALL };
                SetCursor(LoadCursorW(None, shape).ok());
                LRESULT(1)
            }
            // Nobody but us ends them.
            WM_CLOSE => LRESULT(0),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
fn in_corner(x: i32, y: i32, w: i32, h: i32) -> bool {
    x >= w - CORNER && y >= h - CORNER
}

/// A bitmap Windows can read from.
struct Sheet {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}
impl Sheet {
    fn new(w: i32, h: i32) -> Option<Sheet> {
        unsafe {
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bmp.into());
            Some(Sheet { dc, bmp, old, bits: bits as *mut u8, w, h })
        }
    }
    fn fill(&self, b: &[u8]) {
        let n = (self.w * self.h * 4) as usize;
        assert_eq!(b.len(), n);
        unsafe {
            let _ = GdiFlush();
            std::ptr::copy_nonoverlapping(b.as_ptr(), self.bits, n);
        }
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bmp.into());
        }
    }
}

enum Film {
    Moving(Reel),
    Still(Pixels),
}
struct Grab {
    corner: bool,
    from: (i32, i32),
    at: (i32, i32, i32),
}
struct Item {
    id: u32,
    win: isize,
    film: Film,
    /// Of the picture itself.
    shape: (i32, i32),
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    fade: u8,
    sheet: Option<Sheet>,
    frame: Vec<u8>,
    /// Frames in their final size, from the first on, and which of them is shown once all are there.
    ready: Vec<(Vec<u8>, u32)>,
    at: usize,
    due: Option<Instant>,
    loose: bool,
    touched: Instant,
    grab: Option<Grab>,
}

/// So wide, and as high as its shape says, but neither too small to see nor too large.
fn size((w, h): (i32, i32), want: i32) -> (i32, i32) {
    let k = h as f32 / w as f32;
    let most = (LARGEST as f32 / k.max(1.0)).max(1.0);
    let wide = (want as f32).clamp((SMALLEST as f32).min(most), most);
    (wide.round().max(1.0) as i32, (wide * k).round().clamp(1.0, LARGEST as f32) as i32)
}

impl Item {
    fn new(s: Show) -> Option<Item> {
        let film = match Reel::open(s.bytes.clone()) {
            Some(mut r) if r.count() == 1 => {
                r.advance();
                Film::Still(Pixels { w: r.w as u32, h: r.h as u32, bgra: r.canvas().to_vec() })
            }
            Some(r) => Film::Moving(r),
            None => Film::Still(crate::image::decode(&s.bytes, LARGEST as u32).ok()?),
        };
        let shape = match &film {
            Film::Moving(r) => (r.w as i32, r.h as i32),
            Film::Still(p) => (p.w as i32, p.h as i32),
        };
        let (w, h) = size(shape, s.w);
        let win = unsafe {
            let hi = GetModuleHandleW(None).ok()?;
            let through = if s.loose { WINDOW_EX_STYLE(0) } else { WS_EX_TRANSPARENT };
            let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | through;
            let win = CreateWindowExW(ex, CLASS, w!(""), WS_POPUP, s.x, s.y, w, h, None, None, Some(hi.into()), None).ok()?;
            // It stays when the desktop is shown.
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(win, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
            id(win)
        };
        let now = Instant::now();
        let mut i = Item { id: s.id, win, film, shape, x: s.x, y: s.y, w, h, fade: s.fade, sheet: None, frame: vec![], ready: vec![], at: 0, due: None, loose: s.loose, touched: now, grab: None };
        i.keep_in_sight();
        i.step(now);
        unsafe {
            let _ = ShowWindow(hwnd(win), SW_SHOWNOACTIVATE);
        }
        Some(i)
    }
    fn count(&self) -> usize {
        match &self.film {
            Film::Moving(r) => r.count(),
            Film::Still(_) => 1,
        }
    }
    /// The next frame.
    fn step(&mut self, now: Instant) {
        let (n, w, h) = (self.count(), self.w as u32, self.h as u32);
        let whole = self.ready.len() == n && n > 1;
        let ms = match &mut self.film {
            _ if whole => {
                self.at = (self.at + 1) % n;
                self.ready[self.at].1
            }
            Film::Moving(r) => {
                let (i, ms) = r.advance();
                self.frame = scaled(r.canvas(), r.w as u32, r.h as u32, w, h);
                if i == self.ready.len() && n * self.frame.len() <= ROOM {
                    self.ready.push((self.frame.clone(), ms));
                    self.at = i;
                }
                ms
            }
            Film::Still(p) => {
                self.frame = scaled(&p.bgra, p.w, p.h, w, h);
                self.due = None;
                return self.paint();
            }
        };
        // After a pause it goes on from here instead of catching up.
        let ms = Duration::from_millis(ms as u64);
        self.due = Some(self.due.filter(|d| now < *d + ms).unwrap_or(now) + ms);
        self.paint();
    }
    fn paint(&mut self) {
        if self.sheet.as_ref().is_none_or(|s| (s.w, s.h) != (self.w, self.h)) {
            self.sheet = Sheet::new(self.w, self.h);
        }
        let Some(sheet) = &self.sheet else { return };
        let whole = self.ready.len() == self.count() && self.count() > 1;
        let frame = if whole { &self.ready[self.at].0 } else { &self.frame };
        if self.loose {
            sheet.fill(&framed(frame, self.w, self.h));
        } else {
            sheet.fill(frame);
        }
        // While it is being moved one has to see where it is.
        let seen = if self.loose { self.fade.max(60) } else { self.fade };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (seen.min(100) as u32 * 255 / 100) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        unsafe {
            let (at, size, from) = (POINT { x: self.x, y: self.y }, SIZE { cx: self.w, cy: self.h }, POINT::default());
            let _ = UpdateLayeredWindow(hwnd(self.win), None, Some(&at), Some(&size), Some(sheet.dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
    fn resize(&mut self, want: i32) {
        let (w, h) = size(self.shape, want);
        if (w, h) == (self.w, self.h) {
            return;
        }
        // The frame that is there will do until the next one comes.
        let whole = self.ready.len() == self.count() && self.count() > 1;
        let now = if whole { std::mem::take(&mut self.ready[self.at].0) } else { std::mem::take(&mut self.frame) };
        self.frame = scaled(&now, self.w as u32, self.h as u32, w as u32, h as u32);
        self.ready.clear();
        (self.w, self.h) = (w, h);
        if let Film::Still(p) = &self.film {
            self.frame = scaled(&p.bgra, p.w, p.h, w as u32, h as u32);
        }
        self.paint();
    }
    fn loosen(&mut self, on: bool) {
        self.loose = on;
        self.grab = None;
        self.touched = Instant::now();
        unsafe {
            let h = hwnd(self.win);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let through = WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(h, GWL_EXSTYLE, if on { ex & !through } else { ex | through });
        }
        self.paint();
    }
    /// A screen may be gone, and with it the place where it was.
    fn keep_in_sight(&mut self) -> bool {
        unsafe {
            let mid = POINT { x: self.x + self.w / 2, y: self.y + self.h / 2 };
            if !MonitorFromPoint(mid, MONITOR_DEFAULTTONULL).is_invalid() {
                return false;
            }
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromPoint(mid, MONITOR_DEFAULTTONEAREST), &mut m);
            let r = m.rcWork;
            self.x = self.x.min(r.right - self.w).max(r.left);
            self.y = self.y.min(r.bottom - self.h).max(r.top);
            true
        }
    }
    fn placed(&self) -> Event {
        Event::Placed(self.id, self.x, self.y, self.w)
    }
    fn told(&mut self, m: u32, turn: i32, post: &Post<Event>) {
        let (x, y) = cursor();
        self.touched = Instant::now();
        match m {
            WM_DISPLAYCHANGE => {
                if self.keep_in_sight() {
                    self.paint();
                    post(self.placed());
                }
            }
            _ if !self.loose => {}
            WM_LBUTTONDOWN => {
                self.grab = Some(Grab { corner: in_corner(x - self.x, y - self.y, self.w, self.h), from: (x, y), at: (self.x, self.y, self.w) });
                unsafe { SetCapture(hwnd(self.win)) };
            }
            WM_MOUSEMOVE => {
                let Some(g) = &self.grab else { return };
                let (dx, dy, (ox, oy, ow)) = (x - g.from.0, y - g.from.1, g.at);
                if g.corner {
                    // Whichever way it is pulled more.
                    let down = dy * self.shape.0 / self.shape.1.max(1);
                    self.resize(ow + if dx.abs() > down.abs() { dx } else { down });
                } else {
                    (self.x, self.y) = (ox + dx, oy + dy);
                    self.paint();
                }
            }
            WM_LBUTTONUP => {
                if self.grab.take().is_some() {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    if self.keep_in_sight() {
                        self.paint();
                    }
                    post(self.placed());
                }
            }
            WM_CAPTURECHANGED => self.grab = None,
            WM_MOUSEWHEEL => {
                let (cx, cy) = (self.x + self.w / 2, self.y + self.h / 2);
                self.resize(self.w + (self.w / 12).max(4) * turn.signum());
                (self.x, self.y) = (cx - self.w / 2, cy - self.h / 2);
                self.paint();
                post(self.placed());
            }
            WM_RBUTTONUP | WM_LBUTTONDBLCLK => self.fix(post),
            _ => {}
        }
    }
    fn fix(&mut self, post: &Post<Event>) {
        self.loosen(false);
        post(self.placed());
        post(Event::Fixed(self.id));
    }
}
impl Drop for Item {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(hwnd(self.win));
        }
    }
}

fn live(from: Receiver<Cmd>, post: Post<Event>) {
    unsafe {
        let Ok(hi) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&wc);
    }
    let mut all: Vec<Item> = vec![];
    let mut looked = Instant::now();
    loop {
        loop {
            use std::sync::mpsc::TryRecvError::*;
            let c = match from.try_recv() {
                Ok(c) => c,
                Err(Empty) => break,
                Err(Disconnected) => return,
            };
            match c {
                Cmd::Put(s) => {
                    let id = s.id;
                    all.retain(|i| i.id != id);
                    match Item::new(s) {
                        Some(i) => {
                            post(i.placed());
                            all.push(i);
                        }
                        None => post(Event::Failed(id)),
                    }
                }
                Cmd::Loose(id, true) => _ = find(&mut all, id).map(|i| i.loosen(true)),
                Cmd::Loose(id, false) => _ = find(&mut all, id).map(|i| i.fix(&post)),
                Cmd::Fade(id, v) => {
                    if let Some(i) = find(&mut all, id) {
                        i.fade = v;
                        i.paint();
                    }
                }
                Cmd::Remove(id) => all.retain(|i| i.id != id),
            }
        }
        let now = Instant::now();
        for i in &mut all {
            if i.loose && i.grab.is_none() && now >= i.touched + PATIENCE {
                i.fix(&post);
            }
            if i.due.is_some_and(|d| d <= now) {
                i.step(now);
            }
        }
        if now >= looked + Duration::from_secs(1) {
            looked = now;
            above(&all);
        }
        let next = all.iter().filter_map(|i| i.due).chain((!all.is_empty()).then_some(looked + Duration::from_secs(1))).min();
        unsafe {
            // Rounded up, or it would wake too early and turn around in circles.
            let ms = next.map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).as_micros().div_ceil(1000) as u32);
            MsgWaitForMultipleObjects(None, false, ms, QS_ALLINPUT);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        for (win, m, turn) in TOLD.take() {
            if let Some(i) = all.iter_mut().find(|i| i.win == win) {
                i.told(m, turn, &post);
            }
        }
    }
}
fn find(all: &mut [Item], id: u32) -> Option<&mut Item> {
    all.iter_mut().find(|i| i.id == id)
}
/// Games like to be above everything too. Then ours go there once more.
fn above(all: &[Item]) {
    unsafe {
        let f = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(f, Some(&mut pid));
        if f.is_invalid() || pid == GetCurrentProcessId() || GetWindowLongPtrW(f, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
            return;
        }
        for i in all {
            let _ = SetWindowPos(hwnd(i.win), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
}

/// In another size: the average of what comes together, or something between where there is not enough.
fn scaled(b: &[u8], w: u32, h: u32, to_w: u32, to_h: u32) -> Vec<u8> {
    if (w, h) == (to_w, to_h) {
        return b.to_vec();
    }
    if to_w <= w && to_h <= h {
        return Pixels { w, h, bgra: b.to_vec() }.shrink(to_w, to_h).bgra;
    }
    let mut out = Vec::with_capacity((to_w * to_h * 4) as usize);
    // Which two rows or columns a point lies between, and how far from the first, of 256.
    let between = |i: u32, n: u32, to: u32| {
        let at = ((2 * i + 1) as i64 * n as i64 * 256 / (2 * to) as i64 - 128).clamp(0, (n as i64 - 1) * 256) as u32;
        (at / 256, (at / 256 + 1).min(n - 1), at % 256)
    };
    let across: Vec<_> = (0..to_w).map(|x| between(x, w, to_w)).collect();
    for y in 0..to_h {
        let (y0, y1, v) = between(y, h, to_h);
        for (x0, x1, u) in &across {
            for c in 0..4 {
                let p = |x: u32, y: u32| b[((y * w + x) * 4 + c) as usize] as u32;
                let top = p(*x0, y0) * (256 - u) + p(*x1, y0) * u;
                let low = p(*x0, y1) * (256 - u) + p(*x1, y1) * u;
                out.push(((top * (256 - v) + low * v) >> 16) as u8);
            }
        }
    }
    out
}
/// With a frame and a corner to hold it by. What is clear becomes a shade, because clear points do not feel the mouse.
fn framed(b: &[u8], w: i32, h: i32) -> Vec<u8> {
    let mut out = b.to_vec();
    for (n, p) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (n as i32 % w, n as i32 / w);
        if x < 2 || y < 2 || x >= w - 2 || y >= h - 2 || in_corner(x, y, w, h) && (w - x) + (h - y) <= CORNER {
            *p = [247, 162, 122, 255];
        } else if p[3] < 60 {
            *p = [14, 14, 14, 60];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes_keep_the_shape() {
        assert_eq!(size((200, 100), 300), (300, 150));
        assert_eq!(size((200, 100), 1), (SMALLEST, SMALLEST / 2));
        assert_eq!(size((100, 400), 5000), (300, 1200));
        assert_eq!(size((1, 4000), 5000).1, LARGEST);
    }
    #[test]
    fn scaling_keeps_what_is_there() {
        let plain = [10u8, 20, 30, 255].repeat(12);
        for (w, h) in [(4, 3), (2, 2), (9, 7), (8, 2)] {
            assert_eq!(scaled(&plain, 4, 3, w, h), [10u8, 20, 30, 255].repeat((w * h) as usize));
        }
        let two = [[0u8; 4], [255; 4]].concat();
        let wide = scaled(&two, 2, 1, 4, 1);
        assert_eq!((wide[0], wide[15]), (0, 255));
        assert!(wide[4] < wide[8]);
    }
    #[test]
    fn every_point_can_be_held_while_it_is_loose() {
        assert!(framed(&vec![0; 60 * 50 * 4], 60, 50).as_chunks::<4>().0.iter().all(|p| p[3] > 0));
    }
}
