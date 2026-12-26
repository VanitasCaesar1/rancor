//! What other programs offer to do with files: the entries they put into the menu of Windows, to be shown in ours.
//! They live on a thread of their own, as some programs take their time, and end with it.
use crate::image::{self, Pixels};
use crate::util::hwnd;
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default)]
pub struct Offer {
    pub label: String,
    /// What to say to `Offers::choose`. With `sub` it only opens.
    pub id: u32,
    pub icon: Option<Pixels>,
    pub on: bool,
    pub ticked: bool,
    /// New files of all kinds.
    pub news: bool,
    pub sub: Vec<Offer>,
}

/// As long as this exists the programs wait for an answer.
pub struct Offers(Sender<(u32, i32, i32)>);
impl Offers {
    /// Do it. The point is where the pointer is, for programs that show something there.
    pub fn choose(self, id: u32, x: i32, y: i32) {
        let _ = self.0.send((id, x, y));
    }
}

/// What our own menu has already, or what makes no sense outside of Explorer.
const OURS: [&str; 24] = [
    "open",
    "opennew",
    "opennewwindow",
    "opennewtab",
    "opennewprocess",
    "openas",
    "openwith",
    "cut",
    "copy",
    "paste",
    "pastelink",
    "delete",
    "rename",
    "properties",
    "copyaspath",
    "windows.copyaspath",
    "pintohome",
    "pintohomefile",
    "unpinfromhome",
    "pintostartscreen",
    "taskbarpin",
    "taskbarunpin",
    "undo",
    "redo",
];

fn verb(m: &IContextMenu, id: u32) -> String {
    let mut b = [0u16; 128];
    unsafe {
        let _ = m.GetCommandString(id as usize - 1, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), b.len() as u32 - 1);
    }
    crate::util::text(&b).to_lowercase()
}
fn read(m: &IContextMenu, menu: HMENU, deep: u32) -> Vec<Offer> {
    let mut out: Vec<Offer> = vec![];
    unsafe {
        // Many menus are filled only when they open.
        if let Ok(m3) = m.cast::<IContextMenu3>() {
            let _ = m3.HandleMenuMsg2(WM_INITMENUPOPUP, WPARAM(menu.0 as usize), LPARAM(0), None);
        } else if let Ok(m2) = m.cast::<IContextMenu2>() {
            let _ = m2.HandleMenuMsg(WM_INITMENUPOPUP, WPARAM(menu.0 as usize), LPARAM(0));
        }
        for at in 0..GetMenuItemCount(Some(menu)).max(0) as u32 {
            let mut name = [0u16; 256];
            let mut i = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP,
                dwTypeData: PWSTR(name.as_mut_ptr()),
                cch: name.len() as u32 - 1,
                ..Default::default()
            };
            if GetMenuItemInfoW(menu, at, true, &mut i).is_err() || i.fType.contains(MFT_SEPARATOR) {
                continue;
            }
            let t = crate::util::text(&name);
            // The shortcut after the tab is one of Explorer, not of ours.
            let label = t.split('\t').next().unwrap_or("").replace("&&", "\u{1}").replace('&', "").replace('\u{1}', "&").trim().to_string();
            if label.is_empty() {
                continue;
            }
            let sub = if i.hSubMenu.is_invalid() || deep == 0 { vec![] } else { read(m, i.hSubMenu, deep - 1) };
            if !i.hSubMenu.is_invalid() && sub.is_empty() {
                continue;
            }
            if sub.is_empty() && OURS.contains(&verb(m, i.wID).as_str()) {
                continue;
            }
            // Small numbers stand for signs that Windows draws itself.
            let icon = Some(i.hbmpItem).filter(|b| b.0 as isize > 16 || (b.0 as isize) < -1).and_then(|b| image::from_hbitmap(HBITMAP(b.0))).filter(|p| p.w <= 64);
            out.push(Offer { label, id: i.wID, icon, on: !i.fState.contains(MFS_DISABLED), ticked: i.fState.contains(MFS_CHECKED), news: sub.iter().any(|o| verb(m, o.id) == "newfolder"), sub });
        }
    }
    out
}

/// Ask what there is for these files, or for the empty place in a folder. `told` runs on the thread of the programs.
pub fn ask(win: isize, paths: &[String], dir: Option<&str>, told: impl FnOnce(Vec<Offer>) + Send + 'static) -> Offers {
    let (tx, rx) = channel::<(u32, i32, i32)>();
    let (paths, dir) = (paths.to_vec(), dir.map(String::from));
    crate::util::thread("offers", move || unsafe {
        let ole = OleInitialize(None);
        let work = || -> Result<()> {
            let m: IContextMenu = match &dir {
                Some(d) => {
                    let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(d.as_str()), None)?;
                    let f: IShellFolder = i.BindToHandler(None, &BHID_SFObject)?;
                    f.CreateViewObject(hwnd(win))?
                }
                None => crate::folder::with_menu(&paths)?,
            };
            let menu = CreatePopupMenu()?;
            m.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL | CMF_EXPLORE).ok()?;
            told(read(&m, menu, 2));
            if let Some((id, x, y)) = wait(&rx) {
                let i = CMINVOKECOMMANDINFOEX {
                    cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                    fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                    hwnd: hwnd(win),
                    lpVerb: PCSTR((id - 1) as usize as _),
                    lpVerbW: PCWSTR((id - 1) as usize as _),
                    lpDirectoryW: PCWSTR::null(),
                    nShow: SW_SHOWNORMAL.0,
                    ptInvoke: POINT { x, y },
                    ..Default::default()
                };
                let _ = m.InvokeCommand(&i as *const _ as _);
                stay();
            }
            let _ = DestroyMenu(menu);
            Ok(())
        };
        let _ = work();
        if ole.is_ok() {
            OleUninitialize();
        }
    });
    Offers(tx)
}
fn pump() {
    let mut m = MSG::default();
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
/// Until something is chosen, or the menu is closed.
fn wait(rx: &std::sync::mpsc::Receiver<(u32, i32, i32)>) -> Option<(u32, i32, i32)> {
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(c) => return Some(c),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => pump(),
            Err(_) => return None,
        }
    }
}
/// Some programs open a window here and come back at once. It needs this thread for as long as it is there.
fn stay() {
    unsafe extern "system" fn seen(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                *(l.0 as *mut bool) = true;
            }
        }
        true.into()
    }
    let since = Instant::now();
    loop {
        pump();
        let mut any = false;
        unsafe {
            let _ = EnumThreadWindows(GetCurrentThreadId(), Some(seen), LPARAM(&mut any as *mut _ as isize));
        }
        if !any && since.elapsed() > Duration::from_secs(3) {
            return;
        }
        std::thread::sleep(Duration::from_millis(if any { 8 } else { 50 }));
    }
}
