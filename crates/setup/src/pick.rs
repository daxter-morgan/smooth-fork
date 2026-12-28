//! The window that asks a new user which islands to start with: a list with a box to tick and a line about each.
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::islands::{about, choices, name, STARTERS};
use std::cell::RefCell;
use windows::core::{w, Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;

const TITLE: i32 = 100;
const NOTE: i32 = 101;
const LIST: i32 = 102;
const USUAL: i32 = 103;
const OK: i32 = 1;
const CANCEL: i32 = 2;
/// Of the inside, at 96 dpi.
const SIZE: (i32, i32) = (700, 668);
/// The state of a row that says its box is empty; the next one is ticked.
const EMPTY: u32 = 1 << 12;

thread_local! {
    static CHOSEN: RefCell<Option<Vec<Island>>> = const { RefCell::new(None) };
}

/// `None`: the user would rather not install.
pub fn pick() -> Result<Option<Vec<Island>>> {
    CHOSEN.set(None);
    unsafe {
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module,
            lpszClassName: w!("SmoothSetup"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(module), PCWSTR(1 as _)).unwrap_or_default(),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            ..Default::default()
        };
        RegisterClassW(&class);
        let title = HSTRING::from(format!("{} {}", smooth_core::APP, smooth_core::release::Version::own().tag()));
        let h = CreateWindowExW(WS_EX_CONTROLPARENT, w!("SmoothSetup"), &title, STYLE, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, Some(module), None)?;
        let part = |class: PCWSTR, text: &str, style: u32, id: i32| {
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style);
            CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(text), style, 0, 0, 0, 0, Some(h), Some(HMENU(id as usize as _)), Some(module), None)
        };
        part(w!("STATIC"), tr("Choose your islands"), 0, TITLE)?;
        let note = tr("Each of these is one part of the bar. You can switch them on and off, arrange them and set them up at any time under Settings → Islands. Your apps, the clock and the pill in the middle are always there.");
        part(w!("STATIC"), note, 0, NOTE)?;
        let list = part(WC_LISTVIEWW, tr("Choose your islands"), WS_TABSTOP.0 | WS_BORDER.0 | LVS_REPORT | LVS_NOCOLUMNHEADER | LVS_SINGLESEL | LVS_SHOWSELALWAYS, LIST)?;
        part(w!("BUTTON"), tr("Recommended"), WS_TABSTOP.0, USUAL)?;
        part(w!("BUTTON"), tr("Install"), WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32, OK)?;
        part(w!("BUTTON"), tr("Cancel"), WS_TABSTOP.0, CANCEL)?;
        let look = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, None, Some(LPARAM(look as isize)));
        for n in 0..2 {
            let col = LVCOLUMNW { mask: LVCF_WIDTH | LVCF_SUBITEM, cx: 100, iSubItem: n, ..Default::default() };
            SendMessageW(list, LVM_INSERTCOLUMNW, Some(WPARAM(n as usize)), Some(LPARAM(&col as *const _ as isize)));
        }
        for (row, i) in choices().into_iter().enumerate() {
            for (n, text) in [name(i), about(i)].into_iter().enumerate() {
                let text = HSTRING::from(text);
                let item = LVITEMW { mask: LVIF_TEXT, iItem: row as i32, iSubItem: n as i32, pszText: PWSTR(text.as_ptr() as _), ..Default::default() };
                let what = if n == 0 { LVM_INSERTITEMW } else { LVM_SETITEMW };
                SendMessageW(list, what, None, Some(LPARAM(&item as *const _ as isize)));
            }
        }
        usual(list);
        // In the middle of the main screen, and never taller than it.
        let dpi = GetDpiForWindow(h);
        let mut outer = RECT { right: scale(SIZE.0, dpi), bottom: scale(SIZE.1, dpi), ..Default::default() };
        AdjustWindowRectExForDpi(&mut outer, STYLE, false, WS_EX_CONTROLPARENT, dpi)?;
        let mut room = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut room as *mut _ as _), Default::default())?;
        let (w, t) = ((outer.right - outer.left).min(room.right - room.left), (outer.bottom - outer.top).min(room.bottom - room.top));
        let (x, y) = (room.left + (room.right - room.left - w) / 2, room.top + (room.bottom - room.top - t) / 2);
        SetWindowPos(h, None, x, y, w, t, SWP_NOZORDER | SWP_NOACTIVATE)?;
        arrange(h);
        // A test looks at it without disturbing anybody.
        if cfg!(debug_assertions) && std::env::var_os("SMOOTH_TEST").is_some() {
            SetWindowPos(h, None, -4000, 0, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
        } else {
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            let _ = SetFocus(Some(list));
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if !IsDialogMessageW(h, &m).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
    Ok(CHOSEN.take())
}

const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_CLIPCHILDREN.0);

fn scale(n: i32, dpi: u32) -> i32 {
    n * dpi as i32 / 96
}
fn tick(list: HWND, row: i32, on: bool) {
    let state = LIST_VIEW_ITEM_STATE_FLAGS(if on { EMPTY * 2 } else { EMPTY });
    let item = LVITEMW { stateMask: LVIS_STATEIMAGEMASK, state, ..Default::default() };
    unsafe { SendMessageW(list, LVM_SETITEMSTATE, Some(WPARAM(row as usize)), Some(LPARAM(&item as *const _ as isize))) };
}
fn ticked(list: HWND, row: i32) -> bool {
    let state = unsafe { SendMessageW(list, LVM_GETITEMSTATE, Some(WPARAM(row as usize)), Some(LPARAM(LVIS_STATEIMAGEMASK.0 as isize))) };
    state.0 as u32 & LVIS_STATEIMAGEMASK.0 == EMPTY * 2
}
fn usual(list: HWND) {
    choices().iter().enumerate().for_each(|(row, i)| tick(list, row as i32, STARTERS.contains(i)));
}

/// Everything in its place and in the right size of letters for this screen.
fn arrange(h: HWND) {
    unsafe {
        let dpi = GetDpiForWindow(h);
        let px = |n| scale(n, dpi);
        let font = |size, weight| CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let (big, small) = (font(22, 600), font(14, 400));
        let mut r = RECT::default();
        let _ = GetClientRect(h, &mut r);
        let (w, t, pad) = (r.right, r.bottom, px(24));
        let (bw, bh) = (px(120), px(32));
        let foot = t - pad - bh;
        let top = px(20) + px(36) + px(66);
        for (id, x, y, cw, ch, f) in [
            (TITLE, pad, px(20), w - 2 * pad, px(32), big),
            (NOTE, pad, px(56), w - 2 * pad, px(60), small),
            (LIST, pad, top, w - 2 * pad, foot - px(16) - top, small),
            (USUAL, pad, foot, bw, bh, small),
            (OK, w - pad - 2 * bw - px(8), foot, bw, bh, small),
            (CANCEL, w - pad - bw, foot, bw, bh, small),
        ] {
            let Ok(c) = GetDlgItem(Some(h), id) else { continue };
            let old = HGDIOBJ(SendMessageW(c, WM_GETFONT, None, None).0 as _);
            SendMessageW(c, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1)));
            // The small one is shared: it goes with the last that has it.
            if matches!(id, TITLE | CANCEL) && !old.is_invalid() {
                let _ = DeleteObject(old);
            }
            let _ = SetWindowPos(c, None, x, y, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        if let Ok(list) = GetDlgItem(Some(h), LIST) {
            let _ = GetClientRect(list, &mut r);
            let first = px(180);
            for (n, cx) in [(0, first), (1, r.right - first)] {
                SendMessageW(list, LVM_SETCOLUMNWIDTH, Some(WPARAM(n)), Some(LPARAM(cx as isize)));
            }
        }
    }
}

extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COMMAND => {
                let list = GetDlgItem(Some(h), LIST).unwrap_or_default();
                match (wp.0 & 0xffff) as i32 {
                    USUAL => usual(list),
                    OK => {
                        CHOSEN.set(Some(choices().into_iter().enumerate().filter(|(row, _)| ticked(list, *row as i32)).map(|x| x.1).collect()));
                        let _ = DestroyWindow(h);
                    }
                    CANCEL => _ = DestroyWindow(h),
                    _ => {}
                }
                LRESULT(0)
            }
            // The whole row is the button, not only its box, which takes care of itself.
            WM_NOTIFY => {
                let n = &*(lp.0 as *const NMHDR);
                if n.idFrom == LIST as usize && n.code == NM_CLICK {
                    let mut at = LVHITTESTINFO { pt: (*(lp.0 as *const NMITEMACTIVATE)).ptAction, ..Default::default() };
                    SendMessageW(n.hwndFrom, LVM_SUBITEMHITTEST, None, Some(LPARAM(&mut at as *mut _ as isize)));
                    if at.iItem >= 0 && (at.iSubItem > 0 || at.flags != LVHT_ONITEMSTATEICON) {
                        tick(n.hwndFrom, at.iItem, !ticked(n.hwndFrom, at.iItem));
                    }
                }
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC => LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize),
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                arrange(h);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}
