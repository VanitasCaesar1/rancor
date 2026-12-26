//! Three fingers and more on a precision touchpad. Its reports come here as they are; with fewer fingers they
//! are put away at once, and with none there are no reports at all.
use crate::util::{data_dir, reg_delete, reg_set_u32, reg_u32};
use crate::Post;
use rancor_core::gesture::{Finger, Hand, Sign};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use windows::core::w;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad";
/// What Windows does with three and four fingers.
const OF_WINDOWS: [&str; 2] = ["ThreeFingerSlideEnabled", "FourFingerSlideEnabled"];
static THREAD: AtomicU32 = AtomicU32::new(0);

fn note() -> PathBuf {
    data_dir().join("touchpad.json")
}
fn tell_windows() {
    unsafe {
        let name = w!("PrecisionTouchPad");
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(name.0 as isize), SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 200, None);
    }
}
/// Windows would do its own thing with the same fingers.
fn take() {
    if !note().exists() {
        let was: Vec<Option<u32>> = OF_WINDOWS.iter().map(|n| reg_u32(HKEY_CURRENT_USER, KEY, n)).collect();
        if rancor_core::store::save(&note(), &was).is_err() {
            return;
        }
    }
    for n in OF_WINDOWS {
        let _ = reg_set_u32(HKEY_CURRENT_USER, KEY, n, 0);
    }
    crate::util::thread("touchpad", tell_windows);
}
/// The fingers belong to Windows again. Safe to call at any time, from any process.
pub fn restore() {
    if !note().exists() {
        return;
    }
    let was: Vec<Option<u32>> = rancor_core::store::load(&note());
    for (i, n) in OF_WINDOWS.iter().enumerate() {
        match was.get(i).copied().flatten() {
            Some(v) => _ = reg_set_u32(HKEY_CURRENT_USER, KEY, n, v),
            None => reg_delete(HKEY_CURRENT_USER, KEY, n),
        }
    }
    let _ = std::fs::remove_file(note());
    tell_windows();
}

/// Is there one that Windows knows as a precision touchpad?
pub fn there() -> bool {
    unsafe {
        let each = size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0;
        GetRawInputDeviceList(None, &mut n, each);
        let mut v = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let got = GetRawInputDeviceList(Some(v.as_mut_ptr()), &mut n, each);
        if got == u32::MAX {
            return false;
        }
        v.truncate(got as usize);
        v.iter().filter(|d| d.dwType == RIM_TYPEHID).any(|d| {
            let mut i = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
            let mut k = i.cbSize;
            GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICEINFO, Some(&mut i as *mut _ as _), &mut k) != u32::MAX && i.Anonymous.hid.usUsagePage == 0x0D && i.Anonymous.hid.usUsage == 5
        })
    }
}

/// How to read the reports of one pad.
struct Pad {
    about: Vec<u8>,
    /// The parts that each describe a finger.
    slots: Vec<u16>,
    /// One step in millimetres, sideways and up and down.
    unit: (f32, f32),
    /// Those of one moment may come in several reports.
    seen: Vec<Finger>,
    want: usize,
    /// More than two were there a moment ago.
    busy: bool,
    hand: Hand,
}
fn millimetres(c: &HIDP_VALUE_CAPS, usual: f32) -> f32 {
    let steps = (c.LogicalMax - c.LogicalMin).max(1) as f32;
    let size = (c.PhysicalMax - c.PhysicalMin) as f32;
    // The exponent is four bits with a sign; the unit is centimetres or inches.
    let e = (c.UnitsExp & 15) as i32;
    let power = 10f32.powi(if e > 7 { e - 16 } else { e });
    let mm = match c.Units {
        0x11 => size * power * 10.0,
        0x13 => size * power * 25.4,
        _ => 0.0,
    };
    // Some say nothing, or something that cannot be.
    (if (20.0..400.0).contains(&mm) { mm } else { usual }) / steps
}
impl Pad {
    fn new(h: HANDLE) -> Option<Pad> {
        unsafe {
            let mut n = 0;
            GetRawInputDeviceInfoW(Some(h), RIDI_PREPARSEDDATA, None, &mut n);
            let mut about = vec![0u8; n as usize];
            if n == 0 || GetRawInputDeviceInfoW(Some(h), RIDI_PREPARSEDDATA, Some(about.as_mut_ptr() as _), &mut n) == u32::MAX {
                return None;
            }
            let p = PHIDP_PREPARSED_DATA(about.as_ptr() as isize);
            let mut caps = HIDP_CAPS::default();
            HidP_GetCaps(p, &mut caps).ok().ok()?;
            let mut k = caps.NumberInputValueCaps;
            let mut v = vec![HIDP_VALUE_CAPS::default(); k as usize];
            HidP_GetValueCaps(HidP_Input, v.as_mut_ptr(), &mut k, p).ok().ok()?;
            let is = |c: &&HIDP_VALUE_CAPS, u: u16| c.UsagePage == 1 && !c.IsRange && c.Anonymous.NotRange.Usage == u;
            let (x, y) = (v.iter().find(|c| is(c, 0x30))?, v.iter().find(|c| is(c, 0x31))?);
            let unit = (millimetres(x, 105.0), millimetres(y, 65.0));
            let mut slots: Vec<u16> = v.iter().filter(|c| is(c, 0x30)).map(|c| c.LinkCollection).collect();
            slots.sort();
            slots.dedup();
            Some(Pad { slots, unit, seen: vec![], want: 0, busy: false, hand: Hand::default(), about })
        }
    }
    fn report(&mut self, r: &mut [u8]) -> Option<Sign> {
        unsafe {
            let p = PHIDP_PREPARSED_DATA(self.about.as_ptr() as isize);
            let value = |r: &[u8], page: u16, at: u16, what: u16| {
                let mut v = 0u32;
                HidP_GetUsageValue(HidP_Input, page, Some(at), what, &mut v, p, r).is_ok().then_some(v)
            };
            // Only the first report of a moment says how many there are.
            let n = value(r, 0x0D, 0, 0x54).unwrap_or(0) as usize;
            if n > 0 {
                self.seen.clear();
                self.want = n;
            }
            let had = self.want;
            if had == 0 {
                return None;
            }
            if had < 3 && !self.busy {
                self.want = 0;
                return None;
            }
            let room = self.want.min(self.slots.len());
            for s in &self.slots[..room] {
                let mut on = [0u16; 8];
                let mut k = on.len() as u32;
                let touches = HidP_GetUsages(HidP_Input, 0x0D, Some(*s), on.as_mut_ptr(), &mut k, p, r).is_ok() && on[..(k as usize).min(8)].contains(&0x42);
                if let (true, Some(id), Some(x), Some(y)) = (touches, value(r, 0x0D, *s, 0x51), value(r, 1, *s, 0x30), value(r, 1, *s, 0x31)) {
                    self.seen.push(Finger { id, x: x as f32 * self.unit.0, y: y as f32 * self.unit.1 });
                }
            }
            self.want -= room;
            if self.want > 0 {
                return None;
            }
            self.busy = self.seen.len() > 2 || self.busy && !self.seen.is_empty();
            self.hand.frame(&self.seen)
        }
    }
}

type Reading = (HashMap<isize, Option<Pad>>, Option<Post<Sign>>, Vec<u64>);
thread_local! {
    static STATE: RefCell<Reading> = RefCell::new(Default::default());
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_INPUT {
        STATE.with_borrow_mut(|(pads, post, buf)| unsafe {
            let raw = HRAWINPUT(l.0 as _);
            let head = size_of::<RAWINPUTHEADER>() as u32;
            let mut n = 0;
            GetRawInputData(raw, RID_INPUT, None, &mut n, head);
            buf.resize((n as usize).div_ceil(8), 0);
            if n == 0 || GetRawInputData(raw, RID_INPUT, Some(buf.as_mut_ptr() as _), &mut n, head) != n {
                return;
            }
            let r = &*(buf.as_ptr() as *const RAWINPUT);
            if r.header.dwType != RIM_TYPEHID.0 {
                return;
            }
            let Some(pad) = pads.entry(r.header.hDevice.0 as isize).or_insert_with(|| Pad::new(r.header.hDevice)) else { return };
            let (size, count) = (r.data.hid.dwSizeHid as usize, r.data.hid.dwCount as usize);
            let at = std::mem::offset_of!(RAWINPUT, data) + std::mem::offset_of!(RAWHID, bRawData);
            if size == 0 || at + size * count > n as usize {
                return;
            }
            let all = std::slice::from_raw_parts_mut((buf.as_mut_ptr() as *mut u8).add(at), size * count);
            for one in all.chunks_exact_mut(size) {
                if let (Some(s), Some(p)) = (pad.report(one), post.as_ref()) {
                    p(s);
                }
            }
        });
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Listen. Does nothing without a precision touchpad, or if it does so already.
pub fn start(post: Post<Sign>) {
    if THREAD.load(Relaxed) != 0 || !there() {
        return;
    }
    take();
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("pad", move || unsafe {
        STATE.set((HashMap::new(), Some(post), vec![]));
        let c = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("RancorPad"), ..Default::default() };
        RegisterClassW(&c);
        let Ok(h) = CreateWindowExW(Default::default(), w!("RancorPad"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) else { return };
        let on = RAWINPUTDEVICE { usUsagePage: 0x0D, usUsage: 5, dwFlags: RIDEV_INPUTSINK, hwndTarget: h };
        let _ = RegisterRawInputDevices(&[on], size_of::<RAWINPUTDEVICE>() as u32);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        let off = RAWINPUTDEVICE { usUsagePage: 0x0D, usUsage: 5, dwFlags: RIDEV_REMOVE, hwndTarget: HWND::default() };
        let _ = RegisterRawInputDevices(&[off], size_of::<RAWINPUTDEVICE>() as u32);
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
    restore();
}
