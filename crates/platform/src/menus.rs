//! The menus of classic programs. Windows keeps them in one place for all programs, so they can be read from outside;
//! only bringing them up to date and choosing something takes a message to the program itself.
use crate::util::hwnd;
use rancor_core::menubar::{self, Line};
use windows::core::PWSTR;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

fn info(menu: HMENU, at: u32) -> Option<(MENUITEMINFOW, String)> {
    let mut buf = [0u16; 512];
    let mut i = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_STRING | MIIM_SUBMENU,
        dwTypeData: PWSTR(buf.as_mut_ptr()),
        cch: buf.len() as u32 - 1,
        ..Default::default()
    };
    unsafe { GetMenuItemInfoW(menu, at, true, &mut i) }.ok()?;
    let n = (i.cch as usize).min(buf.len());
    Some((i, String::from_utf16_lossy(&buf[..n])))
}
fn count(menu: HMENU) -> u32 {
    unsafe { GetMenuItemCount(Some(menu)) }.clamp(0, 200) as u32
}

/// The menu bar of a window: names, and which menu is behind each. Empty when it has none that others can read. This asks nobody, so it is quick.
pub fn titles(win: isize) -> Vec<(String, isize)> {
    let m = unsafe { GetMenu(hwnd(win)) };
    if m.is_invalid() {
        return vec![];
    }
    let v: Vec<_> = (0..count(m)).filter_map(|i| info(m, i)).filter(|(i, _)| !i.hSubMenu.is_invalid()).map(|(i, t)| (menubar::text(&t).0, i.hSubMenu.0 as isize)).filter(|t| !t.0.is_empty()).collect();
    // One word alone is no menu bar but an odd window.
    if v.len() < 2 {
        vec![]
    } else {
        v
    }
}

fn tell(win: isize, msg: u32, w: usize, l: isize) {
    unsafe {
        SendMessageTimeoutW(hwnd(win), msg, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG | SMTO_BLOCK, 250, None);
    }
}
/// What is in one of its menus now. The program is told first, as many fill in or grey out things only then.
/// It may take a moment, so not for the thread that draws.
pub fn lines(win: isize, menu: isize, at: u32) -> Vec<Option<Line>> {
    let m = HMENU(menu as _);
    if !unsafe { IsMenu(m) }.as_bool() {
        return vec![];
    }
    tell(win, WM_INITMENU, unsafe { GetMenu(hwnd(win)) }.0 as usize, 0);
    tell(win, WM_INITMENUPOPUP, menu as usize, at as isize);
    (0..count(m))
        .map(|i| {
            let (i, t) = info(m, i)?;
            let (label, keys) = menubar::text(&t);
            // Without a text it is a line between groups, or a picture that nobody else can draw.
            if i.fType.contains(MFT_SEPARATOR) || label.is_empty() {
                return None;
            }
            Some(Line { label, keys, tick: i.fState.contains(MFS_CHECKED), off: i.fState.0 & MFS_DISABLED.0 != 0, more: (!i.hSubMenu.is_invalid()).then_some(i.hSubMenu.0 as isize) })
        })
        .collect()
}
/// Choose the line at a place of a menu, as if it had been clicked in the window.
pub fn choose(win: isize, menu: isize, at: u32) -> bool {
    let m = HMENU(menu as _);
    let Some((i, _)) = info(m, at) else { return false };
    let mut how = MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_STYLE, ..Default::default() };
    let by_place = unsafe { GetMenuInfo(m, &mut how) }.is_ok() && how.dwStyle.contains(MNS_NOTIFYBYPOS);
    let r = unsafe {
        if by_place {
            PostMessageW(Some(hwnd(win)), WM_MENUCOMMAND, WPARAM(at as usize), LPARAM(menu))
        } else {
            PostMessageW(Some(hwnd(win)), WM_COMMAND, WPARAM(i.wID as usize & 0xffff), LPARAM(0))
        }
    };
    r.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    #[test]
    fn a_menu_is_read_as_it_is() {
        unsafe {
            let (bar, file, more) = (CreateMenu().unwrap(), CreatePopupMenu().unwrap(), CreatePopupMenu().unwrap());
            AppendMenuW(more, MF_STRING, 7, w!("&Text")).unwrap();
            AppendMenuW(file, MF_STRING, 1, w!("&Open...\tCtrl+O")).unwrap();
            AppendMenuW(file, MF_SEPARATOR, 0, None).unwrap();
            AppendMenuW(file, MF_STRING | MF_GRAYED, 2, w!("&Save")).unwrap();
            AppendMenuW(file, MF_STRING | MF_CHECKED, 3, w!("&Wrap")).unwrap();
            AppendMenuW(file, MF_POPUP, more.0 as usize, w!("&Export")).unwrap();
            AppendMenuW(bar, MF_POPUP, file.0 as usize, w!("&File")).unwrap();
            AppendMenuW(bar, MF_POPUP, more.0 as usize, w!("&Edit")).unwrap();
            let h = CreateWindowExW(Default::default(), w!("STATIC"), w!("menus"), WS_OVERLAPPED, 0, 0, 10, 10, None, Some(bar), None, None).unwrap();
            let t = titles(h.0 as isize);
            assert_eq!(t.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["File", "Edit"]);
            let l = lines(h.0 as isize, t[0].1, 0);
            assert_eq!(l.len(), 5);
            assert_eq!(l[0].as_ref().map(|l| (l.label.as_str(), l.keys.as_str())), Some(("Open...", "Ctrl O")));
            assert!(l[1].is_none() && l[2].as_ref().unwrap().off && l[3].as_ref().unwrap().tick);
            let sub = l[4].as_ref().unwrap().more.unwrap();
            assert_eq!(lines(h.0 as isize, sub, 4)[0].as_ref().unwrap().label, "Text");
            DestroyWindow(h).unwrap();
            assert!(lines(h.0 as isize, t[0].1, 0).is_empty());
        }
    }
}
