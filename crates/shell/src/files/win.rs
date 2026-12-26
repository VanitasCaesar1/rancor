//! An ordinary window without the frame Windows draws: it can be moved, resized, snapped and
//! minimised like any other, but everything in it is ours.
use rancor_compose::Gfx;
use rancor_core::Rect;
use rancor_platform::util::{hwnd, id};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}
/// What happened to a window. Points are its pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Size,
    Move(i32, i32),
    Leave,
    /// With a second click close after the first.
    Press(Button, i32, i32, bool),
    Release(Button, i32, i32),
    Lost,
    Wheel(i32, i32, i32),
    Key(u16),
    Char(char),
    Active(bool),
    Timer(usize),
    Settings,
    Close,
    /// Another copy was started and leaves it to this one: a preview or a folder, and of what.
    Ask(super::What, String),
    /// The screen or what others keep of it has changed; Explorer has started again.
    Screen,
    Shell,
    /// The desktop of Windows may have come over ours, or other windows cover it.
    Around,
    /// Things from elsewhere, or our own, over the window: where, and whether they would be moved.
    Drag(Option<(i32, i32)>),
    Drop(Vec<String>, bool, i32, i32),
}

/// What the window has to know at once when Windows asks what is under the pointer. In pixels.
#[derive(Default)]
pub struct Hold {
    /// Here the window can be taken and moved, but not where something can be clicked.
    pub bar: Vec<Rect>,
    pub spots: Vec<Rect>,
    /// The button that makes it big; Windows shows its layouts there.
    pub big: Rect,
}

thread_local! {
    static HOLDS: RefCell<HashMap<isize, Hold>> = RefCell::new(HashMap::new());
    static WATCHED: Cell<(isize, bool)> = const { Cell::new((0, false)) };
    static CURSOR: Cell<bool> = const { Cell::new(false) };
    static WIDE: Cell<bool> = const { Cell::new(false) };
    static CROSS: Cell<bool> = const { Cell::new(false) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
}
pub fn hold(h: isize, v: Hold) {
    HOLDS.with_borrow_mut(|m| m.insert(h, v));
}
/// The pointer is over a line that can be pulled to the sides.
pub fn wide_cursor(on: bool) {
    if WIDE.replace(on) != on {
        arrow();
    }
}
/// Something can be drawn there.
pub fn cross_cursor(on: bool) {
    if CROSS.replace(on) != on {
        arrow();
    }
}
/// The pointer is over text that can be edited.
pub fn text_cursor(on: bool) {
    if CURSOR.replace(on) != on {
        arrow();
    }
}
fn arrow() {
    unsafe {
        if let Ok(c) = LoadCursorW(
            None,
            if CURSOR.get() {
                IDC_IBEAM
            } else if WIDE.get() {
                IDC_SIZEWE
            } else if CROSS.get() {
                IDC_CROSS
            } else {
                IDC_ARROW
            },
        ) {
            SetCursor(Some(c));
        }
    }
}

/// The window of the desktop, or 0.
static DESK: AtomicIsize = AtomicIsize::new(0);
thread_local! {
    static AGAIN: Cell<u32> = const { Cell::new(0) };
}
unsafe extern "system" fn around(_: HWINEVENTHOOK, _: u32, _: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj == OBJID_WINDOW.0 {
        super::event(DESK.load(Relaxed), Ev::Around);
    }
}

pub const WAKE: u32 = WM_APP + 9;
const CLASS: PCWSTR = w!("RancorWindow");
const HOST: PCWSTR = w!("RancorWindowHost");

fn border(h: HWND) -> i32 {
    unsafe {
        let d = GetDpiForWindow(h);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d)
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let me = id(h);
        let send = |e| super::event(me, e);
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let client = || {
            let mut p = POINT { x, y };
            let _ = ScreenToClient(h, &mut p);
            (p.x, p.y)
        };
        let watch = |outside: bool| {
            if WATCHED.replace((me, outside)) != (me, outside) {
                let flags = if outside { TME_LEAVE | TME_NONCLIENT } else { TME_LEAVE };
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: flags, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
        };
        if let Some(r) = rancor_platform::folder::menu_message(m, w, l) {
            return r;
        }
        let big = w.0 as u32 == HTMAXBUTTON;
        if me == DESK.load(Relaxed) {
            match m {
                WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
                WM_NCCALCSIZE | WM_GETMINMAXINFO => return DefWindowProcW(h, m, w, l),
                // It stays below all other windows, also when it is clicked.
                WM_WINDOWPOSCHANGING => {
                    let p = &mut *(l.0 as *mut WINDOWPOS);
                    if rancor_platform::desk::RAISED.load(Relaxed) {
                        p.flags |= SWP_NOZORDER;
                    } else {
                        p.hwndInsertAfter = HWND_BOTTOM;
                    }
                    return LRESULT(0);
                }
                WM_DISPLAYCHANGE | WM_DPICHANGED => {
                    send(Ev::Screen);
                    return LRESULT(0);
                }
                WM_SETTINGCHANGE => send(Ev::Screen),
                // Nobody closes the desktop with Alt+F4.
                WM_SYSCOMMAND if w.0 as u32 & 0xfff0 == SC_CLOSE => return LRESULT(0),
                _ if m != 0 && m == AGAIN.get() => send(Ev::Shell),
                _ => {}
            }
        }
        match m {
            WM_NCCALCSIZE if w.0 != 0 => {
                let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
                let top = p.rgrc[0].top;
                let r = DefWindowProcW(h, m, w, l);
                if r.0 != 0 {
                    return r;
                }
                // The borders at the sides stay, invisible, to be grabbed; the title goes.
                p.rgrc[0].top = if IsZoomed(h).as_bool() { top + border(h) } else { top };
                return LRESULT(0);
            }
            WM_NCHITTEST => {
                let r = DefWindowProcW(h, m, w, l);
                if r.0 != HTCLIENT as isize {
                    return r;
                }
                let (x, y) = client();
                if y < border(h) && !IsZoomed(h).as_bool() {
                    let mut c = RECT::default();
                    let _ = GetClientRect(h, &mut c);
                    let e = border(h) * 2;
                    return LRESULT(if x < e {
                        HTTOPLEFT
                    } else if x > c.right - e {
                        HTTOPRIGHT
                    } else {
                        HTTOP
                    } as isize);
                }
                let (x, y) = (x as f32, y as f32);
                return LRESULT(HOLDS.with_borrow(|m| {
                    m.get(&me).map_or(HTCLIENT, |o| match () {
                        _ if o.big.contains(x, y) => HTMAXBUTTON,
                        _ if o.bar.iter().any(|r| r.contains(x, y)) && !o.spots.iter().any(|r| r.contains(x, y)) => HTCAPTION,
                        _ => HTCLIENT,
                    })
                }) as isize);
            }
            WM_NCMOUSEMOVE => {
                watch(true);
                let (x, y) = client();
                send(if big { Ev::Move(x, y) } else { Ev::Leave });
                return DefWindowProcW(h, m, w, l);
            }
            WM_NCMOUSELEAVE => {
                WATCHED.set((0, false));
                send(Ev::Leave);
            }
            WM_NCLBUTTONDOWN if big => {
                let (x, y) = client();
                send(Ev::Press(Button::Left, x, y, false));
            }
            WM_NCLBUTTONDBLCLK if big => {}
            WM_NCLBUTTONUP if big => {
                let (x, y) = client();
                send(Ev::Release(Button::Left, x, y));
            }
            WM_MOUSEMOVE => {
                watch(false);
                send(Ev::Move(x, y));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                WATCHED.set((0, false));
                send(Ev::Leave);
            }
            WM_LBUTTONDOWN => send(Ev::Press(Button::Left, x, y, false)),
            WM_LBUTTONDBLCLK => send(Ev::Press(Button::Left, x, y, true)),
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => send(Ev::Press(Button::Right, x, y, false)),
            WM_MBUTTONDOWN => send(Ev::Press(Button::Middle, x, y, false)),
            WM_LBUTTONUP => send(Ev::Release(Button::Left, x, y)),
            WM_RBUTTONUP => send(Ev::Release(Button::Right, x, y)),
            WM_MBUTTONUP => send(Ev::Release(Button::Middle, x, y)),
            WM_XBUTTONUP => {
                // The buttons at the side of a mouse.
                send(Ev::Key(if (w.0 >> 16) & 1 != 0 { VK_BROWSER_BACK.0 } else { VK_BROWSER_FORWARD.0 }));
                return LRESULT(1);
            }
            WM_CAPTURECHANGED => send(Ev::Lost),
            WM_MOUSEWHEEL => {
                let (x, y) = client();
                send(Ev::Wheel((w.0 >> 16) as i16 as i32, x, y));
            }
            WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
                arrow();
                return LRESULT(1);
            }
            WM_KEYDOWN => send(Ev::Key(w.0 as u16)),
            // Alt with an arrow is ours; Alt+F4 and Alt+Space belong to Windows.
            WM_SYSKEYDOWN if [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_RETURN, VK_F10].contains(&VIRTUAL_KEY(w.0 as u16)) => send(Ev::Key(w.0 as u16)),
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        send(Ev::Char(c));
                    }
                }
            }
            WM_ACTIVATE => {
                send(Ev::Active(w.0 & 0xffff != WA_INACTIVE as usize));
                return DefWindowProcW(h, m, w, l);
            }
            WM_SIZE => {
                if w.0 as u32 != SIZE_MINIMIZED {
                    send(Ev::Size);
                }
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                send(Ev::Size);
            }
            WM_GETMINMAXINFO => {
                let i = &mut *(l.0 as *mut MINMAXINFO);
                let k = GetDpiForWindow(h) as f32 / 96.0;
                i.ptMinTrackSize = POINT { x: (520.0 * k) as i32, y: (420.0 * k) as i32 };
            }
            WM_COPYDATA => {
                let d = &*(l.0 as *const COPYDATASTRUCT);
                if d.dwData == LEAVE {
                    PostQuitMessage(0);
                } else if !d.lpData.is_null() {
                    let t = std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2);
                    let what = match d.dwData {
                        LOOK => super::What::Preview,
                        DRAW => super::What::Draw,
                        ASK => super::What::Ask,
                        DESKTOP => super::What::Desktop,
                        _ => super::What::Files,
                    };
                    send(Ev::Ask(what, String::from_utf16_lossy(t)));
                }
                return LRESULT(1);
            }
            WM_SETTINGCHANGE => send(Ev::Settings),
            WM_TIMER if w.0 == SOON => {
                let _ = KillTimer(Some(h), SOON);
                super::woken();
            }
            WM_TIMER => send(Ev::Timer(w.0)),
            WM_CLOSE => send(Ev::Close),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(h), None);
            }
            WM_DESTROY => {
                HOLDS.with_borrow_mut(|m| m.remove(&me));
                if DESK.load(Relaxed) == me {
                    DESK.store(0, Relaxed);
                }
                super::gone(me);
            }
            WAKE => super::woken(),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

pub fn register() -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        for name in [CLASS, HOST, rancor_platform::desk::CLASS] {
            let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}
const OPEN: usize = 1;
const LOOK: usize = 2;
const LEAVE: usize = 3;
const DRAW: usize = 4;
const ASK: usize = 5;
const DESKTOP: usize = 6;
fn home() -> HSTRING {
    rancor_platform::util::data_dir().as_os_str().into()
}
fn tell(what: usize, text: &str) -> bool {
    unsafe {
        let Ok(h) = FindWindowExW(Some(HWND_MESSAGE), None, HOST, &home()) else { return false };
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let t: Vec<u16> = text.encode_utf16().collect();
        let d = COPYDATASTRUCT { dwData: what, cbData: t.len() as u32 * 2, lpData: t.as_ptr() as _ };
        let mut r = 0;
        // Should it hang, a new one is better than none.
        SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 1500, Some(&mut r)).0 != 0 && r == 1
    }
}
/// Leave it to the copy that is running already, if there is one.
pub fn ask(what: super::What, path: &str) -> bool {
    let what = match what {
        super::What::Files => OPEN,
        super::What::Preview => LOOK,
        super::What::Draw => DRAW,
        super::What::Ask => ASK,
        super::What::Desktop => DESKTOP,
    };
    tell(what, path)
}
/// Is there a copy that runs?
pub fn running() -> bool {
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, HOST, &home()).is_ok() }
}
/// The running copy is to end.
pub fn leave() {
    tell(LEAVE, "");
}

/// A window that is never shown and only hears from the threads.
pub fn host() -> Result<isize> {
    unsafe { CreateWindowExW(WS_EX_NOACTIVATE, HOST, &home(), WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(GetModuleHandleW(None)?.into()), None).map(id) }
}
const SOON: usize = 99;
/// More from the mouse or the keyboard is waiting already.
pub fn busy() -> bool {
    unsafe { GetQueueStatus(QS_INPUT) >> 16 != 0 }
}
/// Look again in a moment, whatever else happens.
pub fn soon(host: isize) {
    unsafe {
        SetTimer(Some(hwnd(host)), SOON, 10, None);
    }
}
pub fn wake(host: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(host)), WAKE, WPARAM(0), LPARAM(0));
    }
}

/// A window and the tree of what is seen in it.
pub struct Stage {
    pub h: isize,
    pub root: ContainerVisual,
    _target: DesktopWindowTarget,
    pub scale: f32,
    /// In units of the interface.
    pub w: f32,
    pub hgt: f32,
}
impl Stage {
    /// `size` in units of the interface, in the middle of the screen with the pointer, or a little beside `near`.
    pub fn new(gfx: &Rc<Gfx>, title: &str, size: (f32, f32), near: Option<isize>) -> Result<Stage> {
        unsafe {
            let hi = GetModuleHandleW(None)?;
            let (cx, cy) = rancor_platform::util::cursor();
            // What has no place of its own is nowhere near.
            let mut there = RECT::default();
            let near = near.filter(|h| GetWindowRect(hwnd(*h), &mut there).is_ok() && there.right > there.left);
            let m = match near {
                Some(h) => MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST),
                None => MonitorFromPoint(POINT { x: cx, y: cy }, MONITOR_DEFAULTTOPRIMARY),
            };
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let k = dx as f32 / 96.0;
            let a = i.rcWork;
            let (w, h) = (((size.0 * k) as i32).min((a.right - a.left) * 94 / 100), ((size.1 * k) as i32).min((a.bottom - a.top) * 94 / 100));
            let (mut x, mut y) = (a.left + (a.right - a.left - w) / 2, a.top + (a.bottom - a.top - h) / 2);
            if let Some(n) = near {
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd(n), &mut r);
                (x, y) = (r.left + (r.right - r.left - w) / 2, r.top + (r.bottom - r.top - h) / 2);
                x = x.clamp(a.left, (a.right - w).max(a.left));
                y = y.clamp(a.top, (a.bottom - h).max(a.top));
            }
            if near.is_none() {
                // The next one does not cover the last one.
                let n = COUNT.replace(COUNT.get() + 1) % 6;
                let step = (n as f32 * 28.0 * k) as i32;
                (x, y) = ((x + step).min((a.right - w).max(a.left)), (y + step).min((a.bottom - h).max(a.top)));
            }
            let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, CLASS, &HSTRING::from(title), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, Some(hi.into()), None)?;
            if let Ok(s) = SHGetPropertyStoreForWindow::<IPropertyStore>(h) {
                let _ = s.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(super::ID));
            }
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            // Ask for the frame again, now that the answer is ours.
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            let c = &gfx.compositor;
            let target = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
            let root = c.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            target.SetRoot(&root)?;
            let mut s = Stage { h: id(h), root, _target: target, scale: k, w: 0.0, hgt: 0.0 };
            s.measure();
            Ok(s)
        }
    }
    /// The desktop: as large as the first screen, below everything else, and seen through.
    pub fn desk(gfx: &Rc<Gfx>) -> Result<Stage> {
        unsafe {
            let hi = GetModuleHandleW(None)?;
            let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW, rancor_platform::desk::CLASS, &home(), WS_POPUP, 0, 0, 100, 100, None, None, Some(hi.into()), None)?;
            DESK.store(id(h), Relaxed);
            // A window of this size would pass for a game or a film, and Windows would keep its messages back.
            let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
            AGAIN.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND)] {
                // They end with the process, as the desktop does.
                SetWinEventHook(a, b, None, Some(around), 0, 0, WINEVENT_OUTOFCONTEXT);
            }
            let c = &gfx.compositor;
            let target = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
            let root = c.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            target.SetRoot(&root)?;
            let mut s = Stage { h: id(h), root, _target: target, scale: 1.0, w: 0.0, hgt: 0.0 };
            s.spread();
            Ok(s)
        }
    }
    /// Fill the first screen. Answers what is left of it beside bars, in units of the interface.
    pub fn spread(&mut self) -> Rect {
        unsafe {
            let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            let (a, f) = (i.rcWork, i.rcMonitor);
            let _ = SetWindowPos(hwnd(self.h), Some(HWND_BOTTOM), f.left, f.top, f.right - f.left, f.bottom - f.top, SWP_NOACTIVATE);
            self.measure();
            let k = self.scale;
            rancor_core::rect((a.left - f.left) as f32 / k, (a.top - f.top) as f32 / k, (a.right - a.left) as f32 / k, (a.bottom - a.top) as f32 / k)
        }
    }
    /// Appear without taking the keyboard.
    pub fn lie(&self) {
        unsafe {
            let _ = ShowWindow(hwnd(self.h), SW_SHOWNOACTIVATE);
        }
        rancor_platform::desk::lie_down(self.h);
    }
    /// Ask Windows how big it is now. True when anything is different.
    pub fn measure(&mut self) -> bool {
        unsafe {
            let mut r = RECT::default();
            let _ = GetClientRect(hwnd(self.h), &mut r);
            let k = GetDpiForWindow(hwnd(self.h)).max(48) as f32 / 96.0;
            let new = (k, r.right as f32 / k, r.bottom as f32 / k);
            let was = (self.scale, self.w, self.hgt);
            (self.scale, self.w, self.hgt) = new;
            was != new
        }
    }
    /// Another size, in the middle of the screen or of `near`.
    pub fn resize(&self, size: (f32, f32), near: Option<isize>) {
        unsafe {
            let me = hwnd(self.h);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(near.map_or(me, hwnd), MONITOR_DEFAULTTONEAREST), &mut i);
            let a = i.rcWork;
            let (mut r, mut c) = (RECT::default(), RECT::default());
            let _ = GetWindowRect(me, &mut r);
            let _ = GetClientRect(me, &mut c);
            // The borders that nobody sees count for Windows.
            let more = (r.right - r.left - c.right, r.bottom - r.top - c.bottom);
            let fit = |v: f32, more: i32, room: i32| ((v * self.scale) as i32 + more).min(room * 94 / 100);
            let (w, h) = (fit(size.0, more.0, a.right - a.left), fit(size.1, more.1, a.bottom - a.top));
            let mut o = a;
            if let Some(n) = near {
                let _ = GetWindowRect(hwnd(n), &mut o);
            }
            let x = ((o.left + o.right - w) / 2).clamp(a.left, (a.right - w).max(a.left));
            let y = ((o.top + o.bottom - h) / 2).clamp(a.top, (a.bottom - h).max(a.top));
            let _ = SetWindowPos(me, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    pub fn dark(&self, on: bool) {
        let v = BOOL(on as i32);
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd(self.h), DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const _ as _, 4);
        }
    }
    pub fn show(&self) {
        let quiet = std::env::var_os("RANCOR_TEST").is_some();
        unsafe {
            if quiet {
                // Behind everything, so that nobody is disturbed.
                let _ = ShowWindow(hwnd(self.h), SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(hwnd(self.h), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            } else {
                let _ = ShowWindow(hwnd(self.h), if IsIconic(hwnd(self.h)).as_bool() { SW_RESTORE } else { SW_SHOW });
                crate::win::focus(self.h);
            }
        }
    }
    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(hwnd(self.h), SW_HIDE);
        }
    }
    /// It belongs to another program for a while, so it is no window of its own in the dock.
    pub fn aside(&self) {
        unsafe {
            let h = hwnd(self.h);
            SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize);
        }
    }
    pub fn title(&self, s: &str) {
        unsafe {
            let _ = SetWindowTextW(hwnd(self.h), &HSTRING::from(s));
        }
    }
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
    pub fn timer(&self, id: usize, ms: Option<u32>) {
        unsafe {
            match ms {
                Some(ms) => {
                    SetTimer(Some(hwnd(self.h)), id, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(hwnd(self.h)), id);
                }
            }
        }
    }
    pub fn big(&self) -> bool {
        unsafe { IsZoomed(hwnd(self.h)).as_bool() }
    }
    pub fn command(&self, c: u32) {
        unsafe {
            let _ = PostMessageW(Some(hwnd(self.h)), WM_SYSCOMMAND, WPARAM(c as usize), LPARAM(0));
        }
    }
    /// The picture in the taskbar and in the list of windows.
    pub fn icon(&self) {
        unsafe {
            let Ok(exe) = std::env::current_exe() else { return };
            let mut big = HICON::default();
            if ExtractIconExW(&HSTRING::from(exe.as_os_str()), 1, Some(&mut big), None, 1) > 0 {
                SendMessageW(hwnd(self.h), WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(big.0 as isize)));
            }
        }
    }
}
pub fn destroy(h: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(h));
    }
}
/// The process of the copy that runs.
pub fn process() -> Option<u32> {
    unsafe {
        let h = FindWindowExW(Some(HWND_MESSAGE), None, HOST, &home()).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        (pid != 0).then_some(pid)
    }
}
