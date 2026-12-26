//! Puts a window of its own everywhere and says whether it got there. `pull`: with the mouse as well.
//! That takes the pointer for a few seconds, so only while nobody is using the computer.
use rancor_core::tiling::{Seat, To, Zone, BOTTOM, LEFT, RIGHT, THIRDS, TOP};
use rancor_core::{rect, Rect};
use rancor_platform::{arrange, frames, util, wins};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_GETMINMAXINFO && std::env::args().nth(2).is_some_and(|a| a == "wide") {
            (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 900, y: 300 };
            return LRESULT(0);
        }
        if m == WM_DESTROY {
            PostQuitMessage(0);
        }
        DefWindowProcW(h, m, w, l)
    }
}
fn window() {
    unsafe {
        let i = GetModuleHandleW(None).unwrap();
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: i.into(), lpszClassName: w!("RancorArrangeTest"), hbrBackground: HBRUSH(6 as _), ..Default::default() };
        RegisterClassW(&c);
        let h = CreateWindowExW(Default::default(), w!("RancorArrangeTest"), w!("Rancor test"), WS_OVERLAPPEDWINDOW, 300, 220, 700, 420, None, None, Some(i.into()), None).unwrap();
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        println!("{}", h.0 as isize);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}
struct Child(std::process::Child, isize);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}
fn child(kind: &str) -> Child {
    use std::io::BufRead;
    let mut c = std::process::Command::new(std::env::current_exe().unwrap()).args(["window", kind]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut s = String::new();
    std::io::BufReader::new(c.stdout.take().unwrap()).read_line(&mut s).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    Child(c, s.trim().parse().unwrap())
}
fn work() -> (isize, Rect) {
    unsafe {
        let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        let r = i.rcWork;
        (m.0 as isize, rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32))
    }
}
fn near(a: Rect, b: Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() <= 2.0)
}
fn wait(f: impl Fn() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(2) {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}
fn say(ok: bool, what: &str, more: impl std::fmt::Debug) {
    println!("{} {what} {more:?}", if ok { "ok  " } else { "FAIL" });
}
fn snaps() -> bool {
    unsafe {
        let mut on = windows::core::BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETWINARRANGING, 0, Some(&mut on as *mut _ as _), Default::default());
        on.as_bool()
    }
}

fn places() {
    let (m, area) = work();
    let gap = (8.0 * unsafe { GetDpiForSystem() } as f32 / 96.0).round();
    let c = child("");
    let h = c.1;
    let first = wins::seen(h).unwrap();
    let up = Zone { h: 6, ..RIGHT };
    for (name, z) in [("left", LEFT), ("right", RIGHT), ("third", THIRDS[1]), ("top", TOP), ("bottom", BOTTOM), ("corner", up)] {
        let t = Instant::now();
        arrange::send(h, To::Zone(z), m);
        let (want, got) = (z.place(area, gap), wins::seen(h).unwrap());
        say(near(want, got), name, (got, t.elapsed().as_millis()));
    }
    arrange::send(h, To::Back, m);
    say(wait(|| near(first, wins::seen(h).unwrap())), "back to where it was", wins::seen(h));
    arrange::send(h, To::Max, m);
    say(wait(|| unsafe { IsZoomed(util::hwnd(h)).as_bool() }), "maximised", ());
    arrange::send(h, To::Zone(LEFT), m);
    say(near(LEFT.place(area, gap), wins::seen(h).unwrap()), "maximised, then left", wins::seen(h));
    arrange::send(h, To::Back, m);
    say(wait(|| near(first, wins::seen(h).unwrap())), "back again", wins::seen(h));

    // Kept, moved away, brought back.
    let s = arrange::seat(h, "x").unwrap();
    arrange::send(h, To::Zone(RIGHT), m);
    arrange::sit(h, &s);
    say(near(first, wins::seen(h).unwrap()), "a kept place", &s);
    arrange::sit(h, &Seat { max: true, ..s });
    say(wait(|| unsafe { IsZoomed(util::hwnd(h)).as_bool() }), "a kept place that fills the screen", ());

    let wide = child("wide");
    arrange::send(wide.1, To::Zone(THIRDS[2]), m);
    let r = wins::seen(wide.1).unwrap();
    say(r.right() <= area.right() + 1.0, "too wide for its place, still on the screen", r);

    let ask = |a: DWMWINDOWATTRIBUTE| unsafe {
        let mut v = 0u32;
        (DwmGetWindowAttribute(util::hwnd(h), a, &mut v as *mut _ as _, 4).is_ok(), v)
    };
    frames::wear(frames::Look { active: Some(0xff8800), corners: frames::Corners::Small, title: Some((0x202020, 0xffffff)) });
    say(true, "frames", (ask(DWMWA_WINDOW_CORNER_PREFERENCE), ask(DWMWA_CAPTION_COLOR)));
    frames::restore();
}

fn mouse(x: f32, y: f32, f: MOUSE_EVENT_FLAGS) {
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32);
        let mi = MOUSEINPUT { dx: (x * 65535.0 / (w - 1.0)).round() as i32, dy: (y * 65535.0 / (h - 1.0)).round() as i32, dwFlags: f | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE, ..Default::default() };
        SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }], size_of::<INPUT>() as i32);
    }
}
/// Hold the window by its title and let go there.
fn drag(h: isize, to: (f32, f32), during: impl FnOnce()) {
    let r = wins::seen(h).unwrap();
    let (x, y) = (r.x + r.w * 0.4, r.y + 14.0);
    mouse(x, y, Default::default());
    std::thread::sleep(Duration::from_millis(60));
    mouse(x, y, MOUSEEVENTF_LEFTDOWN);
    for i in 1..=20 {
        let t = i as f32 / 20.0;
        mouse(x + (to.0 - x) * t, y + (to.1 - y) * t, Default::default());
        std::thread::sleep(Duration::from_millis(12));
    }
    std::thread::sleep(Duration::from_millis(120));
    during();
    mouse(to.0, to.1, MOUSEEVENTF_LEFTUP);
    std::thread::sleep(Duration::from_millis(350));
}
fn pull() {
    let t = Instant::now();
    while util::idle_seconds() < 20 {
        if t.elapsed() > Duration::from_secs(55) {
            return println!("somebody is using the computer");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let (_, area) = work();
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32) };
    let gap = (8.0 * unsafe { GetDpiForSystem() } as f32 / 96.0).round();
    let was = util::cursor();
    let before = snaps();
    // Whatever goes wrong, the button does not stay down.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(40));
        mouse(9.0, 9.0, MOUSEEVENTF_LEFTUP);
        rancor_platform::restore();
        println!("FAIL it hangs");
        std::process::exit(1);
    });
    let aims = Arc::new(Mutex::new(vec![]));
    let to = aims.clone();
    arrange::start(Arc::new(move |a: Option<arrange::Aim>| to.lock().unwrap().push(a.map(|a| a.seen))));
    std::thread::sleep(Duration::from_millis(100));
    let c = child("");
    let h = c.1;
    unsafe {
        let _ = SetWindowPos(util::hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    let first = wins::seen(h).unwrap();
    let is = |z: Zone| near(z.place(area, gap), wins::seen(h).unwrap());
    drag(h, (0.0, sh * 0.5), || {
        let last = *aims.lock().unwrap().last().unwrap_or(&None);
        say(last == Some(LEFT.place(area, gap)), "shows where", last)
    });
    say(wait(|| is(LEFT)), "pulled to the left edge", wins::seen(h));
    drag(h, (sw * 0.5, sh * 0.4), || {});
    let r = wins::seen(h).unwrap();
    say((r.w - first.w).abs() < 3.0 && (r.h - first.h).abs() < 3.0, "pulled away it has its size again", r);
    drag(h, (sw - 1.0, 2.0), || {});
    say(wait(|| is(Zone { h: 6, ..RIGHT })), "pulled to a corner", wins::seen(h));
    drag(h, (sw * 0.5, 0.0), || {});
    say(wait(|| unsafe { IsZoomed(util::hwnd(h)).as_bool() }), "pulled to the top", wins::seen(h));
    drag(h, (sw * 0.5, sh * 0.5), || {});
    say(unsafe { !IsZoomed(util::hwnd(h)).as_bool() }, "a maximised window can be pulled away", wins::seen(h));
    drag(h, (sw * 0.5, sh - 1.0), || {});
    say(wait(|| is(THIRDS[1])), "pulled to the bottom", wins::seen(h));
    say(aims.lock().unwrap().last() == Some(&None), "the mark goes away", ());
    mouse(was.0 as f32, was.1 as f32, Default::default());
    arrange::stop();
    say(snaps() == before, "Windows does its own again", before);
}
/// Without the mouse all of it happens on a desktop nobody sees.
fn aside() {
    use windows::Win32::System::StationsAndDesktops::*;
    unsafe {
        let d = CreateDesktopW(w!("rancor-arrange"), None, None, Default::default(), GENERIC_ALL.0, None).unwrap();
        SetThreadDesktop(d).unwrap();
    }
}
fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    match std::env::args().nth(1).as_deref() {
        Some("window") => {
            if std::env::var("RANCOR_ASIDE").is_ok() {
                aside();
            }
            window()
        }
        Some("pull") => pull(),
        _ => {
            aside();
            std::env::set_var("RANCOR_ASIDE", "1");
            places()
        }
    }
}
