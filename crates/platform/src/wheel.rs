//! The wheel of a mouse, evenly. Its steps are taken away and given out again in small parts, one for each picture on
//! the screen. Touchpads do that themselves and are left alone.
use rancor_core::typing::Wheel;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const OURS: usize = 0x534d_4f50;
/// Also what programs send, for tests.
pub static FROM_PROGRAMS: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
thread_local! {
    static TO: RefCell<Option<Sender<f32>>> = const { RefCell::new(None) };
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && w.0 as u32 == WM_MOUSEWHEEL {
            let m = &*(l.0 as *const MSLLHOOKSTRUCT);
            let by = (m.mouseData >> 16) as u16 as i16;
            // Ctrl makes things larger, and that goes in steps. What another program sends is meant as it is.
            let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
            if m.dwExtraInfo != OURS
                && (m.flags & LLMHF_INJECTED == 0 || FROM_PROGRAMS.load(Relaxed))
                && by % 120 == 0
                && !ctrl
                && TO.with_borrow(|t| t.as_ref().is_some_and(|t| t.send(by as f32).is_ok()))
            {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
fn turn(by: i32) {
    let mi = MOUSEINPUT { mouseData: by as u32, dwFlags: MOUSEEVENTF_WHEEL, dwExtraInfo: OURS, ..Default::default() };
    unsafe {
        SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }], size_of::<INPUT>() as i32);
    }
}

pub fn start() {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = channel::<f32>();
    crate::util::thread("wheel", move || {
        let mut w = Wheel::default();
        let mut last = Instant::now();
        // Sleeps until the wheel turns.
        while let Ok(by) = rx.recv() {
            // How long ago that was says whether it is turned quickly.
            w.step(last.elapsed().as_secs_f32());
            w.turn(by);
            // The first part right away.
            let mut dt = 1.0 / 120.0;
            last = Instant::now();
            while let Some(n) = w.step(dt) {
                if n != 0 {
                    turn(n);
                }
                if unsafe { DwmFlush() }.is_err() {
                    std::thread::sleep(Duration::from_millis(8));
                }
                dt = last.elapsed().as_secs_f32().clamp(0.002, 0.05);
                last = Instant::now();
                rx.try_iter().for_each(|by| w.turn(by));
            }
        }
    });
    let (up, ready) = channel();
    crate::util::thread("mouse", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        TO.set(Some(tx));
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = up.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        if let Ok(h) = h {
            let _ = UnhookWindowsHookEx(h);
        }
        TO.set(None);
        THREAD.store(0, Relaxed);
    });
    let _ = ready.recv_timeout(Duration::from_secs(2));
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
