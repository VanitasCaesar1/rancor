//! `lights <out.png>`: open Notepad's kind of window (this example's own), put the buttons on, take a picture of its
//! title bar only, press each, and measure how long it takes until they stand after a move.
#![allow(clippy::zombie_processes)]
use rancor_platform::{image, lights, util, wins};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn shot(r: rancor_core::Rect, to: &str) {
    unsafe {
        let (w, h) = (r.w as i32, r.h as i32);
        let s = GetDC(None);
        let dc = CreateCompatibleDC(Some(s));
        let mut bits = std::ptr::null_mut();
        let i = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let b = CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        SelectObject(dc, b.into());
        let _ = BitBlt(dc, 0, 0, w, h, Some(s), r.x as i32, r.y as i32, SRCCOPY);
        let mut v = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
        v.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        image::save_png(std::path::Path::new(to), &image::Pixels { w: w as u32, h: h as u32, bgra: v }).unwrap();
        ReleaseDC(None, s);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_DESTROY {
            std::process::exit(0);
        }
        DefWindowProcW(h, m, w, l)
    }
}
fn window() {
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("RancorLightsTest"), hbrBackground: HBRUSH(6 as _), ..Default::default() });
        let h = CreateWindowExW(Default::default(), w!("RancorLightsTest"), w!("Garden plans"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 300, 220, 700, 320, None, None, None, None).unwrap();
        println!("{}", h.0 as isize);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}
fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let out = std::env::args().nth(1).unwrap_or_default();
    if out == "window" {
        return window();
    }
    if std::env::args().nth(2).is_some() {
        // Over whatever is in front: only its upper right corner.
        let h = wins::foreground();
        println!("{:?}", lights::find(h));
        let r = wins::seen(h).unwrap();
        let part = rancor_core::rect(r.right() - 420.0, r.y, 420.0, 70.0);
        shot(part, &format!("{out}.before.png"));
        lights::start();
        std::thread::sleep(Duration::from_millis(900));
        shot(part, &out);
        return lights::stop();
    }
    use std::io::BufRead;
    let mut c = std::process::Command::new(std::env::current_exe().unwrap()).arg("window").stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut s = String::new();
    std::io::BufReader::new(c.stdout.take().unwrap()).read_line(&mut s).unwrap();
    let h: isize = s.trim().parse().unwrap();
    let before = wins::foreground();
    wins::activate(h);
    std::thread::sleep(Duration::from_millis(500));
    println!("in front: {}", wins::foreground() == h);
    let t = Instant::now();
    println!("{:?} in {:?}", lights::find(h), t.elapsed());
    lights::start();
    std::thread::sleep(Duration::from_millis(700));
    let r = wins::seen(h).unwrap();
    shot(rancor_core::rect(r.x - 8.0, r.y - 8.0, r.w + 16.0, 90.0), &out);
    let ours = unsafe { FindWindowW(w!("RancorLights"), None).unwrap() };
    let shown = || unsafe { IsWindowVisible(ours).as_bool() };
    println!("shown {}", shown());
    unsafe {
        let _ = SetWindowPos(util::hwnd(h), None, 360, 300, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let t = Instant::now();
        while shown() && t.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let gone = t.elapsed();
        while !shown() && t.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(1));
        }
        println!("moved: away after {gone:?}, back after {:?}", t.elapsed());
        let mut q = RECT::default();
        let _ = GetWindowRect(ours, &mut q);
        let press = |n: i32, q: RECT| {
            let k = GetDpiForWindow(util::hwnd(h)) as f32 / 96.0;
            let x = (q.right - q.left) - ((18 + 21 * n) as f32 * k) as i32;
            let at = LPARAM(((((q.bottom - q.top) / 2) as isize) << 16) | x as isize);
            SendMessageW(ours, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(at));
            SendMessageW(ours, WM_LBUTTONUP, Some(WPARAM(0)), Some(at));
            std::thread::sleep(Duration::from_millis(500));
        };
        press(1, q);
        println!("green: {}", IsZoomed(util::hwnd(h)).as_bool());
        let _ = GetWindowRect(ours, &mut q);
        press(1, q);
        println!("green again: {}", !IsZoomed(util::hwnd(h)).as_bool());
        let _ = GetWindowRect(ours, &mut q);
        press(0, q);
        println!("red: {}", !IsWindow(Some(util::hwnd(h))).as_bool());
    }
    let _ = c.kill();
    lights::stop();
    wins::activate(before);
    std::thread::sleep(Duration::from_millis(80));
}
