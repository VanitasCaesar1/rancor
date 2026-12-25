//! Opens and closes a menu a dozen times in a corner of the screen, and tells how evenly the
//! compositor drew meanwhile: `cargo run --profile fast -p rancor-compose --example menus`.
use rancor_compose::{Backdrop, Gfx, Glass, GlassStyle, Shape};
use rancor_shapes::color::{rgb, Color, Palette};
use rancor_shapes::rect;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::DCompositionWaitForCompositorClock;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_NCHITTEST {
            LRESULT(HTTRANSPARENT as isize)
        } else {
            DefWindowProcW(h, m, w, l)
        }
    }
}
fn wait(time: Duration) {
    let end = Instant::now() + time;
    let mut m = MSG::default();
    while Instant::now() < end {
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            MsgWaitForMultipleObjects(None, false, 4, QS_ALLINPUT);
        }
    }
}
fn main() -> Result<()> {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _q = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let hi = GetModuleHandleW(None)?;
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("RancorBench"), ..Default::default() };
        RegisterClassW(&wc);
        // As large as the screen, as the real one is.
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let h = CreateWindowExW(ex, w!("RancorBench"), w!(""), WS_POPUP, 0, 0, sw, sh, None, None, Some(hi.into()), None)?;
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
        let gfx = Gfx::new()?;
        let target = gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, true)?;
        let top = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&top)?;
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        let pal = Palette::new(true, rgb(0x3b9cff), 0.42);
        let style = GlassStyle::new(&gfx, Backdrop::Live, 1.25, 0.6)?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || loop {
            DCompositionWaitForCompositorClock(None, 200);
            if tx.send(Instant::now()).is_err() {
                return;
            }
        });
        wait(Duration::from_millis(400));
        let (mut made, mut gaps) = (vec![], vec![]);
        for _ in 0..12 {
            rx.try_iter().for_each(drop);
            let t = Instant::now();
            let g = Glass::new(&gfx, (sw as f32, sh as f32))?;
            g.over()?;
            g.style(&style, &pal)?;
            let r = rect(sw as f32 - 380.0, 90.0, 320.0, 420.0);
            g.move_to(Shape { rect: r, radius: 16.0 }, None)?;
            let l = gfx.layer()?;
            l.paint(256.0, 336.0, 1.25, |p| (0..10).for_each(|i| p.fill(rect(14.0, 14.0 + i as f32 * 31.0, 180.0, 12.0), 5.0, Color::WHITE.alpha(0.7))))?;
            let page = gfx.compositor.CreateContainerVisual()?;
            page.Children()?.InsertAtTop(&l.visual)?;
            g.content.Children()?.InsertAtTop(&page)?;
            g.pin(&page, r.w, r.h)?;
            top.Children()?.InsertAtTop(&g.root)?;
            g.pop_in((r.x, r.y), 1.0, Duration::from_millis(84))?;
            made.push(t.elapsed().as_secs_f32() * 1000.0);
            wait(Duration::from_millis(260));
            g.pop_out(Duration::from_millis(112))?;
            wait(Duration::from_millis(180));
            top.Children()?.Remove(&g.root)?;
            let v: Vec<Instant> = rx.try_iter().collect();
            gaps.extend(v.windows(2).map(|w| (w[1] - w[0]).as_secs_f32() * 1000.0));
        }
        let first = made[0];
        gaps.sort_by(f32::total_cmp);
        made.sort_by(f32::total_cmp);
        let at = |v: &[f32], s: f32| v[((v.len() - 1) as f32 * s) as usize];
        println!("making one: first {first:.1} ms, middle {:.1}, worst {:.1}", at(&made, 0.5), at(&made, 1.0));
        let usual = at(&gaps, 0.5);
        println!("{} frames, usual {usual:.1} ms, 95% {:.1}, worst {:.1}, late {}", gaps.len(), at(&gaps, 0.95), at(&gaps, 1.0), gaps.iter().filter(|g| **g > usual * 1.6).count());
    }
    Ok(())
}
