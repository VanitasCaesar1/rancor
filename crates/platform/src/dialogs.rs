//! The windows in which programs ask for a file. They stay what they are: they are only read, kept
//! out of sight, and given an answer, all from outside. No code of ours runs in the other program.
use crate::util::{hwnd, id, text};
use rancor_core::ask::{address, plain, written, Ask, Type, Wants};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_SETSEL};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How long a program may take to answer. It may be busy, and it is in no hurry on our account.
const PATIENCE: u32 = 400;

fn class(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn send(h: HWND, m: u32, w: usize, l: isize) -> Option<usize> {
    let mut r = 0;
    unsafe { (SendMessageTimeoutW(h, m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, PATIENCE, Some(&mut r)).0 != 0).then_some(r) }
}
fn said(h: HWND) -> String {
    let mut b = vec![0u16; 2048];
    send(h, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize);
    text(&b)
}
fn number(h: HWND) -> i32 {
    unsafe { GetDlgCtrlID(h) }
}

struct Part {
    h: HWND,
    class: String,
    id: i32,
    shown: bool,
}
/// Everything in a window, in the order Windows has it.
fn parts(h: HWND) -> Vec<Part> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = unsafe { &mut *(l.0 as *mut Vec<Part>) };
        v.push(Part { h, class: class(h), id: number(h), shown: unsafe { IsWindowVisible(h).as_bool() } });
        TRUE
    }
    let mut v: Vec<Part> = vec![];
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}
fn under(h: HWND, names: &[&str]) -> bool {
    unsafe { GetParent(h).is_ok_and(|p| names.contains(&class(p).as_str())) }
}

/// Could this be one? Cheap enough to be asked of every window that comes up.
pub fn may_be(h: isize) -> bool {
    class(hwnd(h)) == "#32770"
}
/// Is it certain by now that this is one, even if not everything in it is there yet?
pub fn is(h: isize) -> bool {
    parts(hwnd(h)).iter().any(|p| p.class == "SHELLDLL_DefView" && p.id == 1121)
}

struct Fields {
    wants: Wants,
    name: HWND,
    types: Option<HWND>,
    folder: Option<HWND>,
}
/// The parts that matter. `Err`: it asks for more than a file, and only its own window can offer that.
fn fields(v: &[Part]) -> std::result::Result<Fields, &'static str> {
    let find = |c: &str, id: i32| v.iter().find(|p| p.class == c && p.id == id).map(|p| p.h);
    find("SHELLDLL_DefView", 1121).ok_or("no list")?;
    let sinks = ["FloatNotifySink", "CtrlNotifySink"];
    let (wants, name) = match () {
        _ if find("Edit", 1148).is_some() => (Wants::Open, find("Edit", 1148).unwrap()),
        _ if find("Edit", 1152).is_some() => (Wants::Folder, find("Edit", 1152).unwrap()),
        _ => {
            let e = v.iter().find(|p| p.class == "Edit" && p.id == 1001 && under(p.h, &["ComboBox"])).ok_or("no name")?;
            (Wants::Save, e.h)
        }
    };
    let of_name = unsafe { GetParent(name).unwrap_or_default() };
    let boxes: Vec<HWND> = v.iter().filter(|p| p.shown && p.class == "ComboBox" && p.h != of_name && under(p.h, &sinks)).map(|p| p.h).collect();
    let types = if wants == Wants::Save { boxes.first().copied() } else { v.iter().find(|p| p.shown && p.class == "ComboBox" && p.id == 1136).map(|p| p.h) };
    // Ticks, choices and lists a program has put there itself, or a whole page of its own.
    let own = boxes.len() > (wants == Wants::Save) as usize || v.iter().any(|p| p.shown && (p.class == "#32770" || p.class == "Button" && under(p.h, &sinks)));
    // One more button at the bottom, or a tick for “read only”.
    let more = v.iter().any(|p| p.shown && p.class == "Button" && ![1, 2].contains(&p.id) && unsafe { GetParent(p.h).is_ok_and(|q| q == GetAncestor(p.h, GA_ROOT)) });
    if own || more {
        return Err("more than a file");
    }
    let folder = v.iter().find(|p| p.class == "ToolbarWindow32" && p.id == 1001 && under(p.h, &["Breadcrumb Parent"])).map(|p| p.h);
    Ok(Fields { wants, name, types, folder })
}

/// What it asks for. `None`: it is better left to Windows, or not a window that asks for files.
/// It fills up in the first moments, so this waits a little for what is missing.
pub fn read(h: isize) -> Option<Ask> {
    let since = Instant::now();
    let w = hwnd(h);
    loop {
        let v = parts(w);
        let late = since.elapsed() > Duration::from_millis(700);
        match fields(&v) {
            Ok(f) => {
                let folder = f.folder.map(|t| address(&said(t)).to_string()).unwrap_or_default();
                let types: Vec<Type> = f.types.map(choices).unwrap_or_default().iter().map(|t| Type::read(t)).collect();
                if (!folder.is_empty() && (f.types.is_none() || !types.is_empty())) || late {
                    let at = f.types.and_then(|t| send(t, CB_GETCURSEL, 0, 0)).filter(|n| *n < types.len()).unwrap_or(0);
                    let button = unsafe { GetDlgItem(Some(w), 1) }.map(said).unwrap_or_default();
                    return Some(Ask { window: h, wants: f.wants, many: false, title: said(w), button: plain(&button), name: said(f.name), folder, types, at });
                }
            }
            Err("more than a file") => return None,
            Err(_) if late => return None,
            Err(_) => {}
        }
        std::thread::sleep(Duration::from_millis(12));
    }
}
fn choices(h: HWND) -> Vec<String> {
    let n = send(h, CB_GETCOUNT, 0, 0).unwrap_or(0).min(400);
    (0..n)
        .map(|i| {
            let len = send(h, CB_GETLBTEXTLEN, i, 0).filter(|l| *l < 32000).unwrap_or(0);
            let mut b = vec![0u16; len + 2];
            send(h, CB_GETLBTEXT, i, b.as_mut_ptr() as isize);
            text(&b)
        })
        .collect()
}
/// Can several be chosen in its list? What reads the screen aloud has to know that too, so it can be asked for.
/// That takes a fifth of a second, so it is not a part of `read`.
pub fn several(h: isize) -> bool {
    let Some(view) = parts(hwnd(h)).into_iter().find(|p| p.class == "SHELLDLL_DefView" && p.id == 1121).map(|p| p.h) else { return false };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let ask = || -> Result<bool> {
            let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)?;
            let list = a.CreatePropertyCondition(UIA_IsSelectionPatternAvailablePropertyId, &true.into())?;
            let e = a.ElementFromHandle(view)?.FindFirst(TreeScope_Subtree, &list)?;
            let p: IUIAutomationSelectionPattern = e.GetCurrentPatternAs(UIA_SelectionPatternId)?;
            Ok(p.CurrentCanSelectMultiple()?.as_bool())
        };
        ask().unwrap_or(false)
    }
}

/// Out of sight, or back. It stays where it is, so what comes up on top of it is in the right place.
/// False when Windows does not let us: the program runs as administrator.
pub fn veil(h: isize, on: bool) -> bool {
    unsafe {
        let w = hwnd(h);
        let ex = GetWindowLongPtrW(w, GWL_EXSTYLE);
        let bit = WS_EX_LAYERED.0 as isize;
        if !on {
            if ex & bit != 0 {
                let _ = SetLayeredWindowAttributes(w, COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongPtrW(w, GWL_EXSTYLE, ex & !bit);
            }
            return true;
        }
        SetWindowLongPtrW(w, GWL_EXSTYLE, ex | bit);
        GetWindowLongPtrW(w, GWL_EXSTYLE) & bit != 0 && SetLayeredWindowAttributes(w, COLORREF(0), 0, LWA_ALPHA).is_ok()
    }
}
pub fn there(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() && IsWindowVisible(hwnd(h)).as_bool() }
}
/// The window it belongs to, which has to wait for it.
pub fn owner(h: isize) -> Option<isize> {
    unsafe { GetWindow(hwnd(h), GW_OWNER).ok().filter(|o| !o.is_invalid()).map(id) }
}
/// A question it asks itself: is that file to be replaced?
pub fn question(h: isize) -> Option<isize> {
    unsafe {
        let p = GetWindow(hwnd(h), GW_ENABLEDPOPUP).ok().filter(|p| !p.is_invalid() && id(*p) != h && IsWindowVisible(*p).as_bool())?;
        Some(id(p))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The program has its answer and the window is gone.
    Taken,
    /// It is still there: the file is not to be replaced after all, or something is wrong with the name.
    Back,
}
/// Give the answer and wait for what comes of it. Runs on a thread of its own.
/// `asks` is told of a question that comes up on the way.
pub fn answer(a: &Ask, paths: &[String], asks: impl Fn(isize)) -> Outcome {
    let w = hwnd(a.window);
    let Ok(f) = fields(&parts(w)) else { return if there(a.window) { Outcome::Back } else { Outcome::Taken } };
    let mut switched = false;
    if let Some(t) = f.types.filter(|_| !a.types.is_empty()) {
        if send(t, CB_GETCURSEL, 0, 0) != Some(a.at) {
            switched = true;
            send(t, CB_SETCURSEL, a.at, 0);
            // The window hears of it as if somebody had chosen it there.
            if let Ok(p) = unsafe { GetParent(t) } {
                for n in [CBN_SELENDOK, CBN_SELCHANGE] {
                    send(p, WM_COMMAND, (n as usize) << 16 | number(t) as u16 as usize, t.0 as isize);
                }
            }
        }
    }
    let t = HSTRING::from(written(paths));
    // With another type its name gets another ending, a moment later: what is written has to stay.
    let since = Instant::now();
    let mut kept = 0;
    while kept < 3 && since.elapsed() < Duration::from_millis(600) {
        if kept == 0 {
            // As if it had been typed, so that the window hears of it.
            send(f.name, EM_SETSEL, 0, -1);
            send(f.name, EM_REPLACESEL, 1, t.as_ptr() as isize);
        }
        std::thread::sleep(Duration::from_millis(if switched { 25 } else { 4 }));
        kept = if said(f.name) == t.to_string_lossy() { kept + 1 } else { 0 };
    }
    unsafe {
        let ok = GetDlgItem(Some(w), 1).unwrap_or_default();
        let _ = PostMessageW(Some(w), WM_COMMAND, WPARAM(1), LPARAM(ok.0 as isize));
    }
    let (mut since, mut asked, mut inside) = (Instant::now(), None, a.wants != Wants::Folder);
    loop {
        std::thread::sleep(Duration::from_millis(15));
        if !there(a.window) {
            return Outcome::Taken;
        }
        match question(a.window) {
            Some(q) => {
                if asked.replace(q) != Some(q) {
                    asks(q);
                }
                since = Instant::now();
            }
            // Answered with no, or the program has not made up its mind yet.
            None => {
                // Asked for a folder it goes there first, and takes it when it is asked again.
                let here = |f: &Fields| f.folder.is_some_and(|t| address(&said(t)).trim_end_matches('\\').eq_ignore_ascii_case(paths[0].trim_end_matches('\\')));
                if !inside && since.elapsed() > Duration::from_millis(60) && fields(&parts(w)).is_ok_and(|f| here(&f)) {
                    inside = true;
                    since = Instant::now();
                    unsafe {
                        let _ = PostMessageW(Some(w), WM_COMMAND, WPARAM(1), LPARAM(0));
                    }
                }
                let wait = if asked.is_some() { 350 } else { 4000 };
                if since.elapsed() > Duration::from_millis(wait) {
                    return Outcome::Back;
                }
            }
        }
    }
}
/// Nothing is wanted.
pub fn cancel(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_COMMAND, WPARAM(2), LPARAM(0));
    }
}
