//! Pictures of the screen and of single windows, and what is written in them.
use crate::image::Pixels;
use crate::util::hwnd;
use rancor_core::{rect, Rect};
use windows::core::*;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Let something draw into a new picture.
fn drawn(w: i32, h: i32, draw: impl FnOnce(HDC, HDC) -> bool) -> Option<Pixels> {
    if w <= 0 || h <= 0 || w > 32_000 || h > 32_000 {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let made = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|b| {
            let old = SelectObject(dc, b.into());
            let ok = draw(dc, screen);
            let _ = GdiFlush();
            let n = w as usize * h as usize * 4;
            let out = (ok && !bits.is_null()).then(|| std::slice::from_raw_parts(bits as *const u8, n).to_vec());
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
            out
        });
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        made.map(|bgra| Pixels { w: w as u32, h: h as u32, bgra })
    }
}
fn solid(p: &mut Pixels) {
    p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
}

/// What is to be seen on this part of the desktop, without the pointer.
pub fn screen(r: Rect) -> Option<Pixels> {
    let (x, y, w, h) = (r.x as i32, r.y as i32, r.w as i32, r.h as i32);
    let mut p = drawn(w, h, |to, from| unsafe { BitBlt(to, 0, 0, w, h, Some(from), x, y, SRCCOPY | CAPTUREBLT) }.is_ok())?;
    solid(&mut p);
    Some(p)
}
/// How finely the screen shows things there.
fn screen_scale(h: HWND) -> f32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = GetDpiForMonitor(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x.max(48) as f32 / 96.0
}
/// A window as it would look with nothing in front of it, and how large that is compared with what is
/// on the screen: some old programs paint small, and Windows makes them larger. Waits for the window to paint.
pub fn window(h: isize) -> Option<(Pixels, f32)> {
    unsafe {
        let me = hwnd(h);
        let mut all = RECT::default();
        GetWindowRect(me, &mut all).ok()?;
        if IsHungAppWindow(me).as_bool() {
            return None;
        }
        const FULL: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT);
        let mut p = drawn(all.right - all.left, all.bottom - all.top, |to, _| PrintWindow(me, to, FULL).as_bool())?;
        solid(&mut p);
        // Without the borders that nobody sees.
        let seen = crate::wins::seen(h)?;
        let k = GetDpiForWindow(me).max(48) as f32 / 96.0 / screen_scale(me);
        Some((p.cut(rect(seen.x - all.left as f32, seen.y - all.top as f32, seen.w, seen.h).scale(k)), k))
    }
}
/// How round Windows makes its corners, in pixels.
pub fn corners(h: isize) -> f32 {
    unsafe {
        let me = hwnd(h);
        if IsZoomed(me).as_bool() {
            return 0.0;
        }
        let mut how = DWM_WINDOW_CORNER_PREFERENCE::default();
        let _ = DwmGetWindowAttribute(me, DWMWA_WINDOW_CORNER_PREFERENCE, &mut how as *mut _ as _, 4);
        let k = screen_scale(me);
        let framed = GetWindowLongW(me, GWL_STYLE) as u32 & (WS_THICKFRAME.0 | WS_CAPTION.0) != 0;
        match how {
            DWMWCP_DONOTROUND => 0.0,
            DWMWCP_ROUNDSMALL => 4.0 * k,
            DWMWCP_ROUND => 8.0 * k,
            _ if framed => 8.0 * k,
            _ => 0.0,
        }
    }
}

/// What is written in a picture, line by line. Nothing leaves the computer.
pub fn read(p: &Pixels) -> Result<String> {
    // Small writing is read better when it is larger.
    let p = if p.w.max(p.h) < 2600 { &p.doubled() } else { p };
    let most = OcrEngine::MaxImageDimension()?;
    let p = if p.w.max(p.h) > most {
        let k = most as f32 / p.w.max(p.h) as f32;
        &p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)
    } else {
        p
    };
    let w = DataWriter::new()?;
    w.WriteBytes(&p.bgra)?;
    let b = SoftwareBitmap::CreateCopyFromBuffer(&w.DetachBuffer()?, BitmapPixelFormat::Bgra8, p.w as i32, p.h as i32)?;
    let e = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let r = e.RecognizeAsync(&b)?.join()?;
    Ok(r.Lines()?.into_iter().filter_map(|l| l.Text().ok()).map(|t| t.to_string()).collect::<Vec<_>>().join("\n"))
}
