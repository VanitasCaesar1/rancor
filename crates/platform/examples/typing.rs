//! Types into a window of its own to see whether short words, Alt as the command key and the wheel do what they
//! should. That takes the keyboard for some seconds, so only while nobody is using the computer.
use rancor_platform::keys::{self, Key};
use rancor_platform::{util, wheel, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn key(v: VIRTUAL_KEY, up: bool) {
    let ki = KEYBDINPUT { wVk: v, wScan: unsafe { MapVirtualKeyW(v.0 as u32, MAPVK_VK_TO_VSC) } as u16, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() };
    unsafe { SendInput(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }], size_of::<INPUT>() as i32) };
    std::thread::sleep(Duration::from_millis(12));
}
fn tap(with: &[VIRTUAL_KEY], v: VIRTUAL_KEY) {
    with.iter().for_each(|k| key(*k, false));
    key(v, false);
    key(v, true);
    with.iter().rev().for_each(|k| key(*k, true));
}
fn letters(s: &str) {
    for c in s.chars() {
        let k = unsafe { VkKeyScanW(c as u16) };
        tap(if k & 0x100 != 0 { &[VK_SHIFT] } else { &[] }, VIRTUAL_KEY((k & 0xff) as u16));
    }
}
static WHEEL: Mutex<Vec<i32>> = Mutex::new(vec![]);
unsafe extern "system" fn edit(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if m == WM_MOUSEWHEEL {
        WHEEL.lock().unwrap().push((w.0 >> 16) as u16 as i16 as i32);
        return LRESULT(0);
    }
    unsafe { windows::Win32::UI::Shell::DefSubclassProc(h, m, w, l) }
}
fn main() {
    let t = Instant::now();
    while util::idle_seconds() < 20 {
        if t.elapsed() > Duration::from_secs(50) {
            return println!("somebody is using the computer");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(25));
        for k in [VK_LMENU, VK_SHIFT, VK_LWIN, VK_CONTROL] {
            key(k, true);
        }
        println!("FAIL it hangs");
        std::process::exit(1);
    });
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let h = CreateWindowExW(WS_EX_TOPMOST, w!("EDIT"), w!(""), WS_OVERLAPPEDWINDOW | WS_VISIBLE | WINDOW_STYLE(4), 200, 200, 600, 300, None, None, None, None).unwrap();
        let _ = windows::Win32::UI::Shell::SetWindowSubclass(h, Some(edit), 1, 0);
        tx.send(h.0 as isize).unwrap();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
    let h = rx.recv().unwrap();
    let before = wins::foreground();
    wins::activate(h);
    std::thread::sleep(Duration::from_millis(400));
    if wins::foreground() != h {
        return println!("FAIL the window did not get the keyboard");
    }
    let got = Arc::new(Mutex::new(vec![]));
    let to = got.clone();
    keys::MAC.store(true, Relaxed);
    keys::EMOJI.store(true, Relaxed);
    keys::set_shorts(vec![("omw".into(), "on my way 🚀".into())]);
    keys::start(Arc::new(move |k: Key| to.lock().unwrap().push(k)));
    let text = || {
        std::thread::sleep(Duration::from_millis(120));
        let mut b = [0u16; 200];
        let n = unsafe { SendMessageW(util::hwnd(h), WM_GETTEXT, Some(WPARAM(200)), Some(LPARAM(b.as_mut_ptr() as isize))) }.0 as usize;
        String::from_utf16_lossy(&b[..n])
    };
    let say = |ok: bool, what: &str, more: &dyn std::fmt::Debug| println!("{} {what} {more:?}", if ok { "ok  " } else { "FAIL" });
    letters("so omw ");
    say(text() == "so on my way 🚀 ", "a short word", &text());
    letters("Omw.");
    say(text() == "so on my way 🚀 On my way 🚀.", "at the start of a sentence", &text());
    tap(&[VK_LMENU], VK_LEFT);
    letters("x");
    say(text().starts_with("xso"), "Alt+Left goes to the start", &text());
    tap(&[VK_LMENU], VK_RIGHT);
    tap(&[VK_LMENU], VK_BACK);
    say(text().is_empty(), "Alt+Backspace clears the line", &text());
    letters("ab");
    tap(&[VK_LMENU], VK_Z);
    say(text() != "ab", "Alt+Z takes it back", &text());
    say(wins::foreground() == h && unsafe { GetAsyncKeyState(VK_LMENU.0 as i32) } >= 0, "Alt is up, no menu", &());
    keys::write(0, "👨‍👩‍👧 ż");
    say(text().ends_with("👨‍👩‍👧 ż"), "typing emoji", &text());
    tap(&[VK_LWIN], VK_OEM_PERIOD);
    tap(&[VK_LMENU], VK_Q);
    std::thread::sleep(Duration::from_millis(100));
    let keys = got.lock().unwrap().clone();
    say(keys == [Key::Emoji, Key::Quit], "Win+. and Alt+Q", &keys);
    rancor_platform::keys::stop();
    wheel::FROM_PROGRAMS.store(true, Relaxed);
    wheel::start();
    let at = util::cursor();
    let turn = |by: i32| unsafe {
        let _ = SetCursorPos(400, 350);
        let mi = MOUSEINPUT { mouseData: by as u32, dwFlags: MOUSEEVENTF_WHEEL, ..Default::default() };
        SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }], size_of::<INPUT>() as i32);
    };
    turn(-120);
    std::thread::sleep(Duration::from_millis(900));
    let v = WHEEL.lock().unwrap().clone();
    say(v.iter().sum::<i32>() == -120 && v.len() > 8, "one step of the wheel in small parts", &v);
    wheel::stop();
    unsafe {
        let _ = SetCursorPos(at.0, at.1);
    }
    wins::activate(before);
    std::thread::sleep(Duration::from_millis(100));
}
