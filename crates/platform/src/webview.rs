//! A small window with a page in it, for cameras that can only be watched on a page. It is the engine of Edge,
//! which is part of Windows. It lives on a thread of its own, and all of it is gone once the window is closed.
use crate::util::{hwnd, id};
use crate::{log, Post};
use smooth_core::services::may_show;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::{mpsc, Mutex};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{w, Interface, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Look {
    pub name: String,
    pub url: String,
    /// Where the engine keeps who is signed in. It locks that by itself.
    pub home: PathBuf,
    /// Left, top, width and height.
    pub at: (i32, i32, i32, i32),
    pub dark: bool,
    pub on_top: bool,
}
pub enum Event {
    Opened,
    /// The size it had last, if that was a usual one.
    Closed(Option<(i32, i32)>),
    /// There is no engine, or it does not start.
    Failed,
}

/// The window, while there is one.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
static NEXT: Mutex<Option<Look>> = Mutex::new(None);
const SHOW: u32 = WM_APP + 1;
const CLASS: windows::core::PCWSTR = w!("SmoothPage");

thread_local! {
    static VIEW: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
    static POST: RefCell<Option<Post<Event>>> = const { RefCell::new(None) };
}

/// Show this page, in the window that is there or in a new one.
pub fn open(l: Look, post: Post<Event>) {
    if !may_show(&l.url) {
        return post(Event::Failed);
    }
    let busy = {
        let mut next = NEXT.lock().unwrap();
        *next = Some(l);
        BUSY.swap(true, SeqCst)
    };
    if busy {
        nudge(SHOW);
        return;
    }
    let made = std::thread::Builder::new().name("page".into()).spawn(move || {
        POST.set(Some(post.clone()));
        loop {
            if let Err(e) = live() {
                // Whoever closes it before it is ready has had enough, which is no failure.
                if !matches!(e, Error::TaskCanceled) {
                    log::warn(format!("the window with a page: {e}"));
                    post(Event::Failed);
                }
            }
            // One may have been chosen while the window was closing.
            let next = NEXT.lock().unwrap();
            if next.is_none() {
                BUSY.store(false, SeqCst);
                return;
            }
        }
    });
    if made.is_err() {
        BUSY.store(false, SeqCst);
    }
}
pub fn close() {
    nudge(WM_CLOSE);
}
fn nudge(what: u32) {
    let h = WINDOW.load(SeqCst);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(hwnd(h)), what, WPARAM(0), LPARAM(0));
        }
    }
}
/// Above all other windows, or among them.
pub fn on_top(on: bool) {
    let h = WINDOW.load(SeqCst);
    if h != 0 {
        unsafe {
            let _ = SetWindowPos(hwnd(h), Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

fn live() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let r = page();
        let left = WINDOW.load(SeqCst);
        if left != 0 {
            let _ = DestroyWindow(hwnd(left));
        }
        // Its last words, or the next window would take them for its own.
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
        CoUninitialize();
        r
    }
}
unsafe fn page() -> Result<()> {
    let Some(l) = NEXT.lock().unwrap().take() else { return Ok(()) };
    let hi = GetModuleHandleW(None)?;
    let back = CreateSolidBrush(COLORREF(if l.dark { 0x1c1c1c } else { 0xffffff }));
    let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, hbrBackground: back, ..Default::default() };
    // From the second time on it is there already.
    RegisterClassW(&wc);
    let top = if l.on_top { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) };
    let (x, y, w, h) = l.at;
    let win = CreateWindowExW(WS_EX_TOOLWINDOW | top, CLASS, &HSTRING::from(&l.name), WS_OVERLAPPEDWINDOW & !WS_MINIMIZEBOX, x, y, w, h, None, None, Some(hi.into()), None)?;
    WINDOW.store(id(win), SeqCst);
    let dark = BOOL(l.dark as i32);
    let _ = DwmSetWindowAttribute(win, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
    let _ = ShowWindow(win, SW_SHOWNORMAL);
    let _ = SetForegroundWindow(win);
    say(Event::Opened);

    let engine = {
        let (tx, rx) = mpsc::channel();
        let home = HSTRING::from(l.home.as_os_str());
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |done| CreateCoreWebView2EnvironmentWithOptions(None, &home, None, &done).map_err(Error::WindowsError)),
            Box::new(move |code, e| {
                code?;
                let _ = tx.send(e);
                Ok(())
            }),
        )?;
        rx.recv().ok().flatten().ok_or(Error::SendError)?
    };
    let view = {
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |done| engine.CreateCoreWebView2Controller(win, &done).map_err(Error::WindowsError)),
            Box::new(move |code, c| {
                code?;
                let _ = tx.send(c);
                Ok(())
            }),
        )?;
        rx.recv().ok().flatten().ok_or(Error::SendError)?
    };
    if let Ok(v) = view.cast::<ICoreWebView2Controller2>() {
        let g = if l.dark { 0x1c } else { 0xff };
        let _ = v.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: g, G: g, B: g });
    }
    let web = view.CoreWebView2()?;
    guard(&web, win)?;
    VIEW.set(Some(view));
    fit(win);
    // Another one may have been chosen in the meantime.
    let url = match NEXT.lock().unwrap().take() {
        Some(n) => {
            let _ = SetWindowTextW(win, &HSTRING::from(&n.name));
            n.url
        }
        None => l.url,
    };
    web.Navigate(&HSTRING::from(url))?;
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        let _ = TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    Ok(())
}
/// The page gets nothing from us but its place, and stays where pages may be.
unsafe fn guard(web: &ICoreWebView2, win: HWND) -> Result<()> {
    let s = web.Settings()?;
    s.SetAreDevToolsEnabled(false)?;
    s.SetAreHostObjectsAllowed(false)?;
    s.SetIsWebMessageEnabled(false)?;
    s.SetIsStatusBarEnabled(false)?;
    let mut token = 0;
    let go = NavigationStartingEventHandler::create(Box::new(|_, a| {
        let Some(a) = a else { return Ok(()) };
        let mut u = PWSTR::null();
        a.Uri(&mut u)?;
        let u = take_pwstr(u);
        a.SetCancel(!may_show(&u) && u != "about:blank")
    }));
    web.add_NavigationStarting(&go, &mut token)?;
    // What wants a window of its own opens in this one, or the way back would be lost with it.
    let new = NewWindowRequestedEventHandler::create(Box::new(|web, a| {
        let (Some(web), Some(a)) = (web, a) else { return Ok(()) };
        let mut u = PWSTR::null();
        a.Uri(&mut u)?;
        let u = take_pwstr(u);
        a.SetHandled(true)?;
        if may_show(&u) {
            web.Navigate(&HSTRING::from(u))?;
        }
        Ok(())
    }));
    web.add_NewWindowRequested(&new, &mut token)?;
    let h = id(win);
    let fell = ProcessFailedEventHandler::create(Box::new(move |web, a| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(a) = a {
            a.ProcessFailedKind(&mut kind)?;
        }
        log::warn(format!("a part of the page has ended: {}", kind.0));
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0)),
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => web.map_or(Ok(()), |w| w.Reload()),
            _ => Ok(()),
        }
    }));
    web.add_ProcessFailed(&fell, &mut token)?;
    Ok(())
}
fn view() -> Option<ICoreWebView2Controller> {
    VIEW.with_borrow(|v| v.clone())
}
fn say(e: Event) {
    if let Some(p) = POST.with_borrow(|p| p.clone()) {
        p(e);
    }
}
fn fit(h: HWND) {
    let mut r = RECT::default();
    unsafe {
        if let (Some(v), Ok(())) = (view(), GetClientRect(h, &mut r)) {
            let _ = v.SetBounds(r);
        }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_SIZE => {
            if let Some(v) = view() {
                let _ = v.SetIsVisible(wp.0 as u32 != SIZE_MINIMIZED);
            }
            fit(h);
        }
        WM_MOVE | WM_MOVING => {
            if let Some(v) = view() {
                let _ = v.NotifyParentWindowPositionChanged();
            }
            return DefWindowProcW(h, m, wp, lp);
        }
        WM_SETFOCUS => {
            if let Some(v) = view() {
                let _ = v.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        WM_GETMINMAXINFO => {
            let i = &mut *(lp.0 as *mut MINMAXINFO);
            i.ptMinTrackSize = POINT { x: 320, y: 240 };
        }
        WM_DPICHANGED => {
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        // Until the page is there the choice waits.
        SHOW => {
            if let Some(v) = view() {
                if let Some(l) = NEXT.lock().unwrap().take() {
                    let _ = SetWindowTextW(h, &HSTRING::from(&l.name));
                    let _ = v.CoreWebView2().and_then(|w| w.Navigate(&HSTRING::from(&l.url)));
                }
            }
            let _ = SetForegroundWindow(h);
            let _ = SetFocus(Some(h));
        }
        WM_DESTROY => {
            let mut r = RECT::default();
            let usual = !IsZoomed(h).as_bool() && !IsIconic(h).as_bool() && GetWindowRect(h, &mut r).is_ok();
            WINDOW.store(0, SeqCst);
            if let Some(v) = VIEW.take() {
                let _ = v.Close();
            }
            say(Event::Closed(usual.then_some((r.right - r.left, r.bottom - r.top))));
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}
