//! What Windows draws around the windows of others: a line, the corners, the bar with the title. It takes
//! wishes for these from any program, and forgets them with the window.
use crate::util::{data_dir, hwnd, id};
use crate::wins::ordinary;
use std::cell::Cell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How it is without us.
const DEFAULT: u32 = 0xFFFF_FFFF;

/// Colours are 0xRRGGBB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// The line around the window in front.
    pub active: Option<u32>,
    pub corners: Corners,
    /// The bar with the title, and what is written on it.
    pub title: Option<(u32, u32)>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corners {
    #[default]
    Default,
    Round,
    Small,
    Square,
}
static LOOK: Mutex<Option<Look>> = Mutex::new(None);
static THREAD: AtomicU32 = AtomicU32::new(0);
thread_local! {
    static FRONT: Cell<isize> = const { Cell::new(0) };
}

fn note() -> PathBuf {
    data_dir().join("frames.txt")
}
fn set(h: HWND, what: DWMWINDOWATTRIBUTE, v: u32) {
    unsafe {
        let _ = DwmSetWindowAttribute(h, what, &v as *const u32 as *const c_void, 4);
    }
}
fn bgr(c: u32) -> u32 {
    (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff
}
/// All but the line, which only the one in front has.
fn dress(h: HWND, l: &Look, was: &Look) {
    if l.corners != was.corners {
        let c = match l.corners {
            Corners::Default => DWMWCP_DEFAULT,
            Corners::Round => DWMWCP_ROUND,
            Corners::Small => DWMWCP_ROUNDSMALL,
            Corners::Square => DWMWCP_DONOTROUND,
        };
        set(h, DWMWA_WINDOW_CORNER_PREFERENCE, c.0 as u32);
    }
    if l.title != was.title {
        let (back, text) = l.title.map_or((DEFAULT, DEFAULT), |(b, t)| (bgr(b), bgr(t)));
        set(h, DWMWA_CAPTION_COLOR, back);
        set(h, DWMWA_TEXT_COLOR, text);
    }
}
fn each(f: &mut dyn FnMut(HWND)) {
    unsafe extern "system" fn one(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let f = &mut *(l.0 as *mut &mut dyn FnMut(HWND));
            if ordinary(h) {
                f(h)
            }
        }
        BOOL(1)
    }
    let mut f = f;
    unsafe {
        let _ = EnumWindows(Some(one), LPARAM(&mut f as *mut _ as isize));
    }
}
fn front(h: HWND) {
    let l = LOOK.lock().unwrap().unwrap_or_default();
    let h = if ordinary(h) { h } else { HWND::default() };
    let was = FRONT.replace(id(h));
    if was != 0 && was != id(h) {
        set(hwnd(was), DWMWA_BORDER_COLOR, DEFAULT);
    }
    if !h.is_invalid() {
        dress(h, &l, &Look::default());
        if let Some(c) = l.active {
            set(h, DWMWA_BORDER_COLOR, bgr(c));
        }
    }
}
unsafe extern "system" fn hook(_: HWINEVENTHOOK, _: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == OBJID_WINDOW.0 {
        front(h);
    }
}

/// From now on windows look like this; `Look::default()` for the way Windows does it.
pub fn wear(l: Look) {
    let was = LOOK.lock().unwrap().replace(l).unwrap_or_default();
    if was == l {
        return;
    }
    if l == Look::default() {
        return restore();
    }
    let _ = rancor_core::store::write_atomic(&note(), b"1");
    each(&mut |h| dress(h, &l, &was));
    unsafe {
        let t = THREAD.load(Relaxed);
        if t != 0 {
            // Its colour has changed.
            let _ = PostThreadMessageW(t, WM_APP, WPARAM(0), LPARAM(0));
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        crate::util::thread("frames", move || {
            let k = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(hook), 0, 0, WINEVENT_OUTOFCONTEXT);
            THREAD.store(GetCurrentThreadId(), Relaxed);
            let _ = tx.send(());
            front(GetForegroundWindow());
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                if m.message == WM_APP {
                    let h = hwnd(FRONT.get());
                    set(h, DWMWA_BORDER_COLOR, DEFAULT);
                    front(h);
                } else {
                    DispatchMessageW(&m);
                }
            }
            let _ = UnhookWinEvent(k);
            THREAD.store(0, Relaxed);
        });
        let _ = rx.recv_timeout(Duration::from_secs(1));
    }
}
/// Every window as its program and Windows want it. Safe to call at any time, from any process.
pub fn restore() {
    *LOOK.lock().unwrap() = None;
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if THREAD.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    if std::fs::remove_file(note()).is_ok() {
        each(&mut |h| {
            for (what, v) in [(DWMWA_BORDER_COLOR, DEFAULT), (DWMWA_CAPTION_COLOR, DEFAULT), (DWMWA_TEXT_COLOR, DEFAULT), (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT.0 as u32)] {
                set(h, what, v);
            }
        });
    }
}
