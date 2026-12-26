//! Windows that are pulled to an edge of the screen, or sent there with the arrow keys. Windows can do
//! some of that itself; while a window is on the pointer, that part of it rests.
use crate::util::{data_dir, hwnd, id};
use crate::wins::seen;
use crate::Post;
use rancor_core::tiling::{at_edge, step, Seat, To, Way, Zone};
use rancor_core::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The space between windows, in units of the interface.
pub static GAP: AtomicU32 = AtomicU32::new(8);
static ON: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// Where a window was before it was put somewhere, and where it was put.
static BEFORE: Mutex<Option<HashMap<isize, (Rect, Rect)>>> = Mutex::new(None);

/// Where the window on the pointer would go, and where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub win: isize,
    pub now: Rect,
    pub monitor: isize,
    pub seen: Rect,
}

fn note() -> PathBuf {
    data_dir().join("arranging.txt")
}
fn arranging() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWINARRANGING, 0, Some(&mut on as *mut _ as *mut c_void), Default::default());
    }
    on.as_bool()
}
/// Off only while a window is on the pointer: otherwise one that fills the screen could not be pulled away.
/// Until the next start of Windows at most, so nothing is left behind even if everything goes wrong.
fn arrange(on: bool) {
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETWINARRANGING, on as u32, None, Default::default());
    }
}
/// What Windows does at the edges comes back. Safe to call at any time, from any process.
pub fn restore() {
    if std::fs::remove_file(note()).is_ok() {
        arrange(true);
    }
}

fn from(r: RECT) -> Rect {
    rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)
}
/// A monitor: its number, all of it, what is free, and how fine it is.
fn screen(m: HMONITOR) -> Option<(isize, Rect, Rect, f32)> {
    unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        GetMonitorInfoW(m, &mut i).as_bool().then(|| (m.0 as isize, from(i.rcMonitor), from(i.rcWork), x as f32 / 96.0))
    }
}
fn gap(k: f32) -> f32 {
    (GAP.load(Relaxed) as f32 * k).round()
}
fn outer(h: isize) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(h), &mut r).ok()? };
    Some(from(r))
}
/// Can it be made larger and smaller?
fn bends(h: isize) -> bool {
    unsafe { GetWindowLongW(hwnd(h), GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 }
}

/// Neither small nor as large as the screen, so that it has a place of its own. May wait for the program.
fn unfold(h: isize) {
    unsafe {
        let w = hwnd(h);
        let fixed = || IsZoomed(w).as_bool() || IsIconic(w).as_bool();
        if fixed() {
            let _ = ShowWindowAsync(w, SW_SHOWNOACTIVATE);
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(5));
                if !fixed() {
                    break;
                }
            }
        }
    }
}
/// Put what is seen of a window there. The borders nobody sees go over the edge. May wait for the program.
pub fn place(h: isize, to: Rect) -> bool {
    unfold(h);
    unsafe {
        let w = hwnd(h);
        let set = |to: Rect| -> bool {
            let (Some(o), Some(s)) = (outer(h), seen(h)) else { return false };
            let e = [s.x - o.x, s.y - o.y, o.right() - s.right(), o.bottom() - s.bottom()].map(|v| v.clamp(0.0, 40.0));
            let r = rect(to.x - e[0], to.y - e[1], to.w + e[0] + e[2], to.h + e[1] + e[3]);
            SetWindowPos(w, None, r.x as i32, r.y as i32, r.w as i32, r.h as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS).is_ok()
        };
        if !set(to) {
            return false;
        }
        // Moved to a screen of another scale it changes its size; and what cannot be as small as this
        // stays at the edge it was sent to instead of going over it.
        for _ in 0..2 {
            std::thread::sleep(Duration::from_millis(50));
            let Some(s) = seen(h) else { break };
            let Some((_, _, work, k)) = screen(MonitorFromRect(&RECT { left: to.x as i32, top: to.y as i32, right: to.right() as i32, bottom: to.bottom() as i32 }, MONITOR_DEFAULTTONEAREST)) else {
                break;
            };
            let (wide, high) = (s.w - to.w, s.h - to.h);
            if wide.abs() < 2.0 && high.abs() < 2.0 && (s.x - to.x).abs() < 2.0 && (s.y - to.y).abs() < 2.0 {
                break;
            }
            let x = if s.w > to.w + 2.0 && to.right() + gap(k) + 2.0 >= work.right() { to.right() - s.w } else { to.x };
            let y = if s.h > to.h + 2.0 && to.bottom() + gap(k) + 2.0 >= work.bottom() { to.bottom() - s.h } else { to.y };
            set(rect(x, y, to.w.max(s.w.min(work.w)), to.h.max(s.h.min(work.h))));
        }
        true
    }
}
fn remember(h: isize, was: Rect, now: Rect) {
    let mut b = BEFORE.lock().unwrap();
    let m = b.get_or_insert_default();
    // Put from one place to the next, it still goes back to where it was at first.
    let was = m.get(&h).filter(|(_, put)| near(*put, was)).map_or(was, |x| x.0);
    m.insert(h, (was, now));
    if m.len() > 200 {
        m.retain(|h, _| unsafe { IsWindow(Some(hwnd(*h))).as_bool() });
    }
}
fn near(a: Rect, b: Rect) -> bool {
    (a.x - b.x).abs() < 12.0 && (a.y - b.y).abs() < 12.0 && (a.w - b.w).abs() < 12.0 && (a.h - b.h).abs() < 12.0
}
/// Where it was before, if it is still where it was put.
fn before(h: isize) -> Option<Rect> {
    let now = seen(h)?;
    BEFORE.lock().unwrap().as_ref()?.get(&h).filter(|b| near(b.1, now)).map(|b| b.0)
}

/// Do it, on that monitor. May wait for the program.
pub fn send(h: isize, to: To, monitor: isize) -> bool {
    unsafe {
        let w = hwnd(h);
        match to {
            To::Max => ShowWindowAsync(w, SW_MAXIMIZE).as_bool(),
            To::Away => ShowWindowAsync(w, SW_MINIMIZE).as_bool(),
            To::Back if IsZoomed(w).as_bool() => ShowWindowAsync(w, SW_RESTORE).as_bool(),
            To::Back => before(h).is_some_and(|r| place(h, r)),
            To::Zone(z) => {
                let Some((_, _, work, k)) = screen(HMONITOR(monitor as _)) else { return false };
                let to = z.place(work, gap(k));
                unfold(h);
                let was = seen(h);
                let done = place(h, to);
                if let (true, Some(was)) = (done, was) {
                    remember(h, was, seen(h).unwrap_or(to));
                }
                done
            }
        }
    }
}
/// What the menu offers. May wait for the program.
pub fn on_its_screen(h: isize, z: Zone) {
    send(h, To::Zone(z), unsafe { MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST) }.0 as isize);
}

/// The screens from the left, the way arrangements count them.
fn in_order() -> Vec<isize> {
    let mut all = crate::util::monitors();
    all.sort_by_key(|m| (m.x, m.y));
    all.into_iter().map(|m| m.id).collect()
}
/// Where a window is, to be found again there.
pub fn seat(h: isize, app: &str) -> Option<Seat> {
    unsafe {
        let w = hwnd(h);
        let m = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
        let (n, _, work, _) = screen(m)?;
        let r = seen(h).filter(|_| !IsIconic(w).as_bool())?;
        let at = [(r.x - work.x) / work.w, (r.y - work.y) / work.h, r.w / work.w, r.h / work.h];
        Some(Seat { app: app.into(), at, max: IsZoomed(w).as_bool(), screen: in_order().iter().position(|m| *m == n)? })
    }
}
/// Bring a window to its seat, in front of what is not part of it. May wait for the program.
pub fn sit(h: isize, s: &Seat) {
    let all = in_order();
    let Some((_, _, work, _)) = all.get(s.screen).or(all.first()).and_then(|m| screen(HMONITOR(*m as _))) else { return };
    let [x, y, w, hh] = s.at;
    let to = rect((work.x + x * work.w).round(), (work.y + y * work.h).round(), (w * work.w).round(), (hh * work.h).round());
    unsafe {
        let v = hwnd(h);
        if s.max {
            // On the right screen first.
            if !IsZoomed(v).as_bool() || MonitorFromWindow(v, MONITOR_DEFAULTTONEAREST) != MonitorFromPoint(POINT { x: to.cx() as i32, y: to.cy() as i32 }, MONITOR_DEFAULTTONEAREST) {
                place(h, to.inset(work.w * 0.1, work.h * 0.1));
            }
            let _ = ShowWindowAsync(v, SW_MAXIMIZE);
        } else {
            place(h, to);
        }
        // Only this puts it above others without giving it the keyboard.
        if GetWindowLongW(v, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
            for z in [HWND_TOPMOST, HWND_NOTOPMOST] {
                let _ = SetWindowPos(v, Some(z), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
    }
}

/// An arrow key together with the Windows key. With Shift it goes to the next screen.
pub fn key(way: Way, shift: bool) {
    unsafe {
        let w = GetAncestor(GetForegroundWindow(), GA_ROOT);
        let h = id(w);
        if w.is_invalid() || crate::wins::fullscreen(h).is_some() || !crate::wins::ordinary(w) {
            return;
        }
        crate::util::thread("tile", move || {
            let w = hwnd(h);
            let m = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
            let Some((n, _, work, k)) = screen(m) else { return };
            let max = IsZoomed(w).as_bool();
            let zone = if max { None } else { seen(h).and_then(|r| Zone::of(r, work, gap(k))) };
            if shift {
                return next_screen(h, way, n, zone, max);
            }
            let to = step(zone, max, way);
            if !bends(h) && !matches!(to, To::Away | To::Back) {
                return;
            }
            send(h, to, n);
        });
    }
}
fn next_screen(h: isize, way: Way, now: isize, zone: Option<Zone>, max: bool) {
    let all = in_order();
    let (Some(i), n) = (all.iter().position(|m| *m == now), all.len()) else { return };
    let to = all[if matches!(way, Way::Left | Way::Up) { (i + n - 1) % n } else { (i + 1) % n }];
    if to == now {
        return;
    }
    let (Some((_, _, a, _)), Some((_, _, b, _)), Some(r)) = (screen(HMONITOR(now as _)), screen(HMONITOR(to as _)), seen(h)) else { return };
    match zone {
        Some(z) => _ = send(h, To::Zone(z), to),
        None => {
            let (w, hh) = (r.w.min(b.w), r.h.min(b.h));
            let part = |v: f32, from: f32, all: f32| if all > 1.0 { ((v - from) / all).clamp(0.0, 1.0) } else { 0.5 };
            let q = rect(b.x + (b.w - w) * part(r.x, a.x, a.w - r.w), b.y + (b.h - hh) * part(r.y, a.y, a.h - r.h), w, hh);
            place(h, q);
            if max {
                unsafe {
                    let _ = ShowWindowAsync(hwnd(h), SW_MAXIMIZE);
                }
            }
        }
    }
}

/// A window on the pointer.
struct Pull {
    win: isize,
    from: (i32, i32),
    /// Its place at first, all of it, and what is seen of it.
    first: Rect,
    seen: Rect,
    aim: Option<(To, isize)>,
    begun: bool,
}
thread_local! {
    static POST: RefCell<Option<Post<Option<Aim>>>> = const { RefCell::new(None) };
    static PULL: RefCell<Option<Pull>> = const { RefCell::new(None) };
    /// It is let go for a moment, to be taken again with the size it had before.
    static AGAIN: Cell<Option<(isize, Rect)>> = const { Cell::new(None) };
    static TIMER: Cell<usize> = const { Cell::new(0) };
}
fn tell(a: Option<Aim>) {
    POST.with_borrow(|p| {
        if let Some(p) = p {
            p(a)
        }
    });
}
fn button() -> bool {
    unsafe { GetAsyncKeyState(if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON.0 } else { VK_LBUTTON.0 } as i32) < 0 }
}
fn begin(h: HWND) {
    unsafe {
        let win = id(h);
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let (Some(first), Some(now), true) = (outer(win), seen(win), button() && bends(win)) else { return };
        // Pulling at an edge begins with the same event.
        let title = c.y as f32 > now.y + 6.0 && c.x as f32 > now.x + 9.0 && (c.x as f32) < now.right() - 9.0;
        if let Some(old) = before(win).filter(|_| title) {
            // While it is being moved its size is not ours to change.
            BEFORE.lock().unwrap().as_mut().map(|b| b.remove(&win));
            if PostMessageW(Some(h), WM_CANCELMODE, WPARAM(0), LPARAM(0)).is_ok() {
                AGAIN.set(Some((win, old)));
                return;
            }
        }
        if arranging() && rancor_core::store::write_atomic(&note(), b"1").is_ok() {
            arrange(false);
        }
        PULL.set(Some(Pull { win, from: (c.x, c.y), first, seen: now, aim: None, begun: false }));
        TIMER.set(SetTimer(None, 0, 10, None));
    }
}
/// It has been let go, and it gets its old size, under the pointer at the same part of its title.
fn again(h: HWND, old: Rect) {
    unsafe {
        let (Some(o), Some(s)) = (outer(id(h)), seen(id(h))) else { return };
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let part = ((c.x as f32 - s.x) / s.w).clamp(0.0, 1.0);
        let (x, w, high) = (c.x as f32 - part * old.w - (s.x - o.x), old.w + o.w - s.w, old.h + o.h - s.h);
        let _ = SetWindowPos(h, None, x as i32, o.y as i32, w as i32, high as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        if button() {
            let at = (c.y as u16 as isize) << 16 | c.x as u16 as isize;
            let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_MOVE as usize | HTCAPTION as usize), LPARAM(at));
        }
    }
}
fn follow() {
    unsafe {
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let said = PULL.with_borrow_mut(|p| {
            let p = p.as_mut()?;
            let now = outer(p.win)?;
            if !p.begun {
                if (now.w - p.first.w).abs() > 1.0 || (now.h - p.first.h).abs() > 1.0 {
                    // Its size changes, so it is not being moved.
                    return Some(Err(()));
                }
                if (c.x - p.from.0).abs() + (c.y - p.from.1).abs() < 12 {
                    return None;
                }
                p.begun = true;
            }
            let free = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
            let m = MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST);
            let (n, all, work, k) = screen(m)?;
            let to = if free { None } else { at_edge(c.x as f32, c.y as f32, all, (3.0 * k).max(2.0)).map(|t| (t, n)) };
            if to == p.aim {
                return None;
            }
            p.aim = to;
            Some(Ok(to.map(|(t, n)| Aim { win: p.win, now, monitor: n, seen: if let To::Zone(z) = t { z.place(work, gap(k)) } else { work } })))
        });
        match said {
            Some(Ok(a)) => tell(a),
            Some(Err(())) => drop(end()),
            None => {}
        }
    }
}
fn end() -> Option<Pull> {
    unsafe {
        let _ = KillTimer(None, TIMER.take());
    }
    let p = PULL.take();
    if p.is_some() {
        restore();
    }
    p
}
unsafe extern "system" fn hook(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj != OBJID_WINDOW.0 || h.is_invalid() {
        return;
    }
    if ev == EVENT_SYSTEM_MOVESIZESTART {
        end();
        return begin(h);
    }
    if let Some((_, old)) = AGAIN.take().filter(|a| a.0 == id(h)) {
        return again(h, old);
    }
    let Some(p) = end() else { return };
    tell(None);
    // Escape puts it back; then nothing is wanted.
    let given_up = unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } < 0;
    if let Some((to, m)) = p.aim.filter(|_| !given_up) {
        crate::util::thread("tile", move || {
            if send(p.win, to, m) {
                // It goes back to where it was taken from, not to the edge where it was let go.
                if let (To::Zone(_), Some(now)) = (to, seen(p.win)) {
                    BEFORE.lock().unwrap().get_or_insert_default().insert(p.win, (p.seen, now));
                }
            }
        });
    }
}

/// Watch what is pulled around. `post` hears where it would go, and `None` when it is over.
pub fn start(post: Post<Option<Aim>>) {
    if ON.swap(true, Relaxed) {
        return;
    }
    crate::util::thread("pulls", move || unsafe {
        POST.set(Some(post));
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let k = SetWinEventHook(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND, None, Some(hook), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == WM_TIMER {
                follow();
            } else {
                DispatchMessageW(&m);
            }
        }
        let _ = UnhookWinEvent(k);
        end();
    });
}
pub fn stop() {
    if ON.swap(false, Relaxed) {
        for _ in 0..50 {
            let t = THREAD.swap(0, Relaxed);
            if t != 0 {
                unsafe {
                    let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    restore();
}
