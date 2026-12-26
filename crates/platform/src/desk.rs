//! The desktop of Windows: its icons, out of sight while ours are there, and always back again.
//! Nothing is written into the settings of Windows. Explorer shows its icons by itself when it starts.
use crate::util::{data_dir, hwnd, id};
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::PtInRect;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The class of our own desktop, one for each data folder, which is its title.
pub const CLASS: PCWSTR = w!("RancorDesk");

fn note() -> PathBuf {
    data_dir().join("desk.txt")
}
/// Where Explorer keeps the view with the icons: in the desktop itself, or in a window behind it.
fn view() -> Option<HWND> {
    unsafe {
        let inside = |h: HWND| FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).ok();
        if let Some(v) = FindWindowW(w!("Progman"), None).ok().and_then(inside) {
            return Some(v);
        }
        let mut after = None;
        while let Ok(h) = FindWindowExW(None, after, w!("WorkerW"), None) {
            if let Some(v) = inside(h) {
                return Some(v);
            }
            after = Some(h);
        }
        None
    }
}
fn icons() -> Option<HWND> {
    view().and_then(|v| unsafe { FindWindowExW(Some(v), None, w!("SysListView32"), None).ok() })
}

/// Take the icons of Windows away. Who had none before gets none later either.
pub fn veil() {
    let Some(h) = icons() else { return };
    unsafe {
        if IsWindowVisible(h).as_bool() && rancor_core::store::write_atomic(&note(), b"1").is_ok() {
            // Not waiting: if Explorer hangs, we must not hang with it.
            let _ = ShowWindowAsync(h, SW_HIDE);
        }
    }
}
/// Our desktop, if there is one.
pub fn ours() -> Option<isize> {
    let home = HSTRING::from(data_dir().as_os_str());
    unsafe { FindWindowExW(None, None, CLASS, &home).ok().map(id) }
}
/// Ours goes, and the icons of Windows come back. Safe to call at any time, from any process.
pub fn restore() {
    unsafe {
        if let Some(h) = ours() {
            let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if note().exists() {
            if let Some(h) = icons() {
                let _ = ShowWindow(h, SW_SHOWNA);
            }
            let _ = std::fs::remove_file(note());
        }
    }
}

/// Can enough of a window at the bottom be seen to be worth moving? Not while the computer is locked.
pub fn seen(h: isize) -> bool {
    use windows::Win32::System::StationsAndDesktops::*;
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
            Ok(d) => _ = CloseDesktop(d),
            Err(_) => return false,
        }
    }
    // A strip beside a bar is no reason to go on.
    free(h) > 0.16
}
/// How much of a window lies under no other one.
pub fn free(h: isize) -> f32 {
    use windows::Win32::Graphics::Dwm::*;
    unsafe {
        let mut me = RECT::default();
        if GetWindowRect(hwnd(h), &mut me).is_err() {
            return 1.0;
        }
        let mut over = vec![];
        let mut w = GetTopWindow(None).ok();
        while let Some(x) = w.filter(|x| !x.is_invalid() && *x != hwnd(h) && over.len() < 400) {
            let ex = WINDOW_EX_STYLE(GetWindowLongW(x, GWL_EXSTYLE) as u32);
            // What can be looked or clicked through covers nothing. Our own bars are such windows too.
            if IsWindowVisible(x).as_bool() && !IsIconic(x).as_bool() && (ex & (WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE)).0 == 0 && !crate::wins::cloaked(x) {
                let mut r = RECT::default();
                if DwmGetWindowAttribute(x, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_ok() {
                    over.push(r);
                }
            }
            w = GetWindow(x, GW_HWNDNEXT).ok();
        }
        const N: i32 = 16;
        let (w, t) = (me.right - me.left, me.bottom - me.top);
        let free = (0..N * N)
            .filter(|i| {
                let p = POINT { x: me.left + w * (i % N * 2 + 1) / (N * 2), y: me.top + t * (i / N * 2 + 1) / (N * 2) };
                !over.iter().any(|r| PtInRect(r, p).as_bool())
            })
            .count();
        free as f32 / (N * N) as f32
    }
}

/// Put a window right above another one.
fn above(h: HWND, other: HWND) {
    unsafe {
        let before = GetWindow(other, GW_HWNDPREV).ok().filter(|x| !x.is_invalid());
        if before != Some(h) {
            let _ = SetWindowPos(h, Some(before.unwrap_or(HWND_TOP)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_NOOWNERZORDER);
        }
    }
}
/// What lies on the desktop, below every window of a program: one that shows, one that takes the clicks. When
/// they are in place already, this costs next to nothing.
pub fn float(show: isize, input: isize) {
    match ours().filter(|h| unsafe { IsWindowVisible(hwnd(*h)).as_bool() }) {
        Some(d) => above(hwnd(input), hwnd(d)),
        None => lie_down(input),
    }
    above(hwnd(show), hwnd(input));
}

/// Right above the desktop of Windows, wherever that is: mostly below all windows, but “show desktop” brings it
/// over them. When it is there already, nothing is moved.
pub fn lie_down(h: isize) {
    unsafe {
        let Ok(mut shell) = FindWindowW(w!("Progman"), None) else { return };
        // Explorer may keep its icons in another window above that one.
        let mut w = GetWindow(shell, GW_HWNDPREV).ok();
        while let Some(x) = w.filter(|x| !x.is_invalid()) {
            if crate::wins::class(x) == "WorkerW" && IsWindowVisible(x).as_bool() {
                shell = x;
            }
            w = GetWindow(x, GW_HWNDPREV).ok();
        }
        above(hwnd(h), shell);
    }
}
