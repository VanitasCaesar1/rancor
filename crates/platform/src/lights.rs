//! Red, yellow and green over the buttons of the window in front. The buttons of the program stay where they are,
//! under a small window of ours in the colour of its title bar; nothing is changed in the program.
use crate::util::{hwnd, id};
use crate::wins::{ordinary, seen};
use rancor_core::{rect, Rect};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Where the buttons of a window are, as seen from its upper right corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The part they take up; to the left of the corner is negative.
    pub area: Rect,
    /// Which there are: put away, enlarge, close.
    pub has: [bool; 3],
}
/// Ask the window itself what is there. Takes a moment, and some do not answer.
pub fn find(h: isize) -> Option<Spot> {
    unsafe {
        let r = seen(h)?;
        let w = hwnd(h);
        let k = GetDpiForWindow(w).max(96) as f32 / 96.0;
        let ask = |x: f32, y: f32| {
            let l = (y as i32 as u16 as isize) << 16 | (x as i32 as u16 as isize);
            let mut out = 0usize;
            let ok = SendMessageTimeoutW(w, WM_NCHITTEST, WPARAM(0), LPARAM(l), SMTO_ABORTIFHUNG | SMTO_BLOCK, 40, Some(&mut out)).0 != 0;
            ok.then_some(out as u32)
        };
        let mut at: [Option<(f32, f32)>; 3] = [None; 3];
        let y = r.y + 15.0 * k;
        let (mut x, mut nothing) = (r.right() - 2.0, 0);
        while x > r.x && r.right() - x < 230.0 * k {
            let i = match ask(x, y)? {
                HTMINBUTTON => Some(0),
                HTMAXBUTTON => Some(1),
                HTCLOSE => Some(2),
                _ => None,
            };
            match i {
                Some(i) => {
                    let b = at[i].get_or_insert((x, x));
                    (b.0, nothing) = (x, 0);
                }
                None => nothing += 1,
            }
            // Past the last of them.
            if nothing > 8 && at[2].is_some() {
                break;
            }
            x -= 4.0;
        }
        let close = at[2]?;
        let left = at.iter().flatten().map(|b| b.0).fold(close.0, f32::min) - 4.0;
        let mid = (close.0 + close.1) / 2.0;
        let mut high = 15.0 * k;
        while high < 60.0 * k && ask(mid, r.y + high)? == HTCLOSE {
            high += 2.0;
        }
        // Where Windows draws the title bar it is the one who knows how wide they are.
        let (mut b, mut c) = (RECT::default(), POINT::default());
        let _ = ClientToScreen(w, &mut c);
        let theirs = DwmGetWindowAttribute(w, DWMWA_CAPTION_BUTTON_BOUNDS, &mut b as *mut _ as _, size_of::<RECT>() as u32).is_ok() && c.y as f32 > r.y + 20.0 * k;
        let mut out = RECT::default();
        let _ = GetWindowRect(w, &mut out);
        let left = if theirs && b.right > b.left { left.min((out.left + b.left) as f32) } else { left };
        let high = if theirs { (c.y as f32 - r.y).min(high.max(b.bottom as f32)) } else { high };
        Some(Spot { area: rect(left - r.right(), 0.0, r.right() - left, high.round()), has: [at[0].is_some(), at[1].is_some(), true] })
    }
}

const COLOURS: [(u32, u32); 3] = [(0xfebc2e, 0xd89e24), (0x28c840, 0x1aab29), (0xff5f57, 0xe0443e)];
/// Straight from top to bottom: what is right beside them, one colour for each row.
fn beside(x: i32, y: i32, h: i32) -> Vec<u32> {
    unsafe {
        let screen = GetDC(None);
        let v = (0..h).map(|i| GetPixel(screen, x, y + i).0).map(|c| (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff).collect();
        ReleaseDC(None, screen);
        v
    }
}
/// The picture: the colour of the title bar, and the buttons on it. `over`: the pointer is there, so they say what they do.
fn paint(w: i32, h: i32, k: f32, rows: &[u32], has: [bool; 3], over: bool, down: Option<usize>) -> Vec<u32> {
    let mut px: Vec<u32> = (0..h).flat_map(|y| std::iter::repeat_n(rows.get(y as usize).copied().unwrap_or(0) | 0xff00_0000, w as usize)).collect();
    let mix = |a: u32, b: u32, t: f32| {
        let part = |s: u32| ((a >> s & 255) as f32 + ((b >> s & 255) as f32 - (a >> s & 255) as f32) * t).round() as u32;
        0xff00_0000 | part(16) << 16 | part(8) << 8 | part(0)
    };
    for (i, (cx, cy)) in centres(w as f32, h as f32, k, has).into_iter().enumerate().filter_map(|(i, c)| Some((i, c?))) {
        let r = 6.5 * k;
        let (fill, rim) = COLOURS[i];
        let (fill, rim) = if down == Some(i) { (mix(fill, 0, 0.25), mix(rim, 0, 0.25)) } else { (fill, rim) };
        let reach = r.ceil() as i32 + 1;
        for y in (cy as i32 - reach).max(0)..(cy as i32 + reach + 1).min(h) {
            for x in (cx as i32 - reach).max(0)..(cx as i32 + reach + 1).min(w) {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let d = dx.hypot(dy);
                let p = &mut px[(y * w + x) as usize];
                *p = mix(*p, rim, (r - d + 0.5).clamp(0.0, 1.0));
                *p = mix(*p, fill, (r - 0.8 * k - d + 0.5).clamp(0.0, 1.0));
                if over {
                    // A line of some length around the middle, and how far this point is from it.
                    let line = |ax: f32, ay: f32| {
                        let along = (dx * ax + dy * ay).clamp(-2.9 * k, 2.9 * k);
                        (dx - along * ax).hypot(dy - along * ay)
                    };
                    let s = std::f32::consts::FRAC_1_SQRT_2;
                    let d = match i {
                        0 => line(1.0, 0.0),
                        1 => line(1.0, 0.0).min(line(0.0, 1.0)),
                        _ => line(s, s).min(line(s, -s)),
                    };
                    *p = mix(*p, 0, (0.75 * k - d + 0.5).clamp(0.0, 1.0) * 0.62);
                }
            }
        }
    }
    px
}
/// Close to each other, as on a Mac, but on the side where people look for them here.
fn centres(w: f32, h: f32, k: f32, has: [bool; 3]) -> [Option<(f32, f32)>; 3] {
    let mut x = w - 18.0 * k;
    let mut out = [None; 3];
    for i in [2, 1, 0] {
        if has[i] {
            out[i] = Some((x.round(), (h / 2.0).round()));
            x -= 21.0 * k;
        }
    }
    out
}

struct On {
    win: isize,
    spot: Spot,
    /// Where the window was when this was put there.
    at: Rect,
    k: f32,
    rows: Vec<u32>,
    over: bool,
    down: Option<usize>,
}
thread_local! {
    static OURS: RefCell<(isize, Option<On>)> = const { RefCell::new((0, None)) };
    /// It is being moved: until it stands still its own buttons do.
    static AWAY: RefCell<bool> = const { RefCell::new(false) };
}
static THREAD: AtomicU32 = AtomicU32::new(0);
const LOOK: usize = 1;
const AGAIN: usize = 2;
const PLACE: usize = 3;

fn show() {
    OURS.with_borrow_mut(|(ours, on)| unsafe {
        let me = hwnd(*ours);
        let Some(o) = on else {
            let _ = ShowWindow(me, SW_HIDE);
            return;
        };
        let (w, h) = (o.spot.area.w as i32, o.spot.area.h as i32);
        let px = paint(w, h, o.k, &o.rows, o.spot.has, o.over, o.down);
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let i = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        if let Ok(b) = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut bits, None, 0) {
            std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
            let old = SelectObject(dc, b.into());
            let at = POINT { x: (o.at.right() + o.spot.area.x) as i32, y: o.at.y as i32 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(me, Some(screen), Some(&at), Some(&SIZE { cx: w, cy: h }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
            // Right above it, and under everything that is above it.
            let above = GetWindow(hwnd(o.win), GW_HWNDPREV).ok().filter(|a| *a != me);
            if above.is_some() || GetWindow(hwnd(o.win), GW_HWNDPREV).is_err() {
                let _ = SetWindowPos(me, Some(above.unwrap_or(HWND_TOP)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            } else {
                let _ = ShowWindow(me, SW_SHOWNOACTIVATE);
            }
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    });
}
/// Look at the window in front anew.
fn look(all: bool) {
    let h = unsafe { GetForegroundWindow() };
    let win = id(h);
    let wanted = ordinary(h) && !AWAY.with_borrow(|a| *a) && crate::wins::fullscreen(win).is_none();
    let known = OURS.with_borrow(|(_, on)| on.as_ref().filter(|o| o.win == win).map(|o| (o.spot, o.over)));
    let spot = match known {
        Some((s, _)) if !all => Some(s),
        _ => find(win),
    };
    let new = spot.filter(|s| wanted && s.area.w > 30.0 && s.area.h > 16.0).and_then(|spot| {
        let at = seen(win)?;
        let k = unsafe { GetDpiForWindow(h) }.max(96) as f32 / 96.0;
        let rows = beside((at.right() + spot.area.x) as i32 - 2, at.y as i32, spot.area.h as i32);
        Some(On { win, spot, at, k, rows, over: known.is_some_and(|k| k.1), down: None })
    });
    OURS.with_borrow_mut(|o| o.1 = new);
    show();
}
fn later(what: usize, ms: u32) {
    OURS.with_borrow(|o| unsafe { SetTimer(Some(hwnd(o.0)), what, ms, None) });
}
unsafe extern "system" fn event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if obj != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let ours = OURS.with_borrow(|o| o.1.as_ref().map(|o| o.win));
    match ev {
        EVENT_SYSTEM_FOREGROUND => {
            AWAY.set(false);
            OURS.with_borrow_mut(|o| o.1 = None);
            show();
            later(LOOK, 30);
        }
        EVENT_SYSTEM_MOVESIZESTART => {
            AWAY.set(true);
            OURS.with_borrow_mut(|o| o.1 = None);
            show();
        }
        EVENT_SYSTEM_MOVESIZEEND => {
            AWAY.set(false);
            later(LOOK, 30);
        }
        // Moved by a program, or made larger.
        EVENT_OBJECT_LOCATIONCHANGE if Some(id(h)) == ours => {
            let moved = OURS.with_borrow(|o| o.1.as_ref().is_some_and(|o| seen(o.win) != Some(o.at)));
            // Only somewhere else: it goes along.
            let along = OURS.with_borrow_mut(|o| {
                let o = o.1.as_mut()?;
                let now = seen(o.win).filter(|r| (r.w, r.h) == (o.at.w, o.at.h))?;
                o.at = now;
                Some(())
            });
            if moved && along.is_some() {
                show();
                later(PLACE, 120);
            } else if moved {
                OURS.with_borrow_mut(|o| o.1 = None);
                show();
                later(LOOK, 60);
            }
        }
        // Another tab, perhaps with another colour.
        EVENT_OBJECT_NAMECHANGE if Some(id(h)) == ours => later(PLACE, 80),
        _ => {}
    }
}
fn hit(o: &On, x: i32, y: i32) -> Option<usize> {
    let c = centres(o.spot.area.w, o.spot.area.h, o.k, o.spot.has);
    c.iter().position(|c| c.is_some_and(|c| (x as f32 - c.0).abs() < 10.5 * o.k && (y as f32 - c.1).abs() < 11.0 * o.k))
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
        match m {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_TIMER => {
                let _ = KillTimer(Some(h), w.0);
                look(w.0 == LOOK);
                if w.0 == LOOK {
                    // Many draw their title bar anew a little after they have come to the front.
                    later(AGAIN, 260);
                }
            }
            WM_MOUSEMOVE => {
                let fresh = OURS.with_borrow_mut(|o| o.1.as_mut().is_some_and(|o| !std::mem::replace(&mut o.over, true)));
                if fresh {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                    show();
                }
            }
            WM_MOUSELEAVE => {
                OURS.with_borrow_mut(|o| {
                    if let Some(o) = &mut o.1 {
                        (o.over, o.down) = (false, None);
                    }
                });
                show();
            }
            WM_LBUTTONDOWN => {
                let on = OURS.with_borrow_mut(|o| {
                    let o = o.1.as_mut()?;
                    o.down = hit(o, x, y);
                    Some((o.win, o.down.is_some()))
                });
                match on {
                    Some((_, true)) => show(),
                    // Between them it is still the title bar.
                    Some((win, false)) => {
                        let mut c = POINT::default();
                        let _ = GetCursorPos(&mut c);
                        let _ = PostMessageW(Some(hwnd(win)), WM_SYSCOMMAND, WPARAM(SC_MOVE as usize | HTCAPTION as usize), LPARAM((c.y as u16 as isize) << 16 | c.x as u16 as isize));
                    }
                    None => {}
                }
            }
            WM_LBUTTONUP => {
                let done = OURS.with_borrow_mut(|o| {
                    let o = o.1.as_mut()?;
                    let was = o.down.take()?;
                    (hit(o, x, y) == Some(was)).then_some((o.win, was))
                });
                show();
                if let Some((win, i)) = done {
                    let v = hwnd(win);
                    let what = [SC_MINIMIZE, if IsZoomed(v).as_bool() { SC_RESTORE } else { SC_MAXIMIZE }, SC_CLOSE][i];
                    let _ = PostMessageW(Some(v), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0));
                }
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

pub fn start() {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("lights", move || unsafe {
        let i = GetModuleHandleW(None).unwrap_or_default();
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: i.into(), lpszClassName: w!("RancorLights"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&c);
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(h) = CreateWindowExW(ex, w!("RancorLights"), None, WS_POPUP, 0, 0, 1, 1, None, None, Some(i.into()), None) else { return };
        OURS.with_borrow_mut(|o| *o = (id(h), None));
        AWAY.set(false);
        let hooks = [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND), (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE)]
            .map(|(a, b)| SetWinEventHook(a, b, None, Some(event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS));
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        look(true);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        for k in hooks {
            let _ = UnhookWinEvent(k);
        }
        let _ = DestroyWindow(h);
        THREAD.store(0, Relaxed);
    });
    let _ = rx.recv_timeout(Duration::from_secs(1));
}
pub fn stop() {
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
}
