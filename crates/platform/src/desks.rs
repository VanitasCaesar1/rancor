//! Virtual desktops. Windows documents only how to ask which one a window is on; for the rest there
//! are interfaces of the shell itself. Those get a new id whenever they change, so asking for the id
//! we know either gives exactly what is described here or nothing at all, and then keys do the job.
use crate::keys;
use crate::util::{hwnd, thread};
use crate::Post;
use std::ffi::c_void;
use std::sync::mpsc::{channel, Sender};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desk {
    pub id: u128,
    /// Empty if nobody gave it one.
    pub name: String,
}
/// All desktops from the left, and which one is on the screens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desks {
    pub all: Vec<Desk>,
    pub at: usize,
    /// The windows that are on others than this one.
    pub away: Vec<(isize, u128)>,
    /// Whether windows can be moved from one to another.
    pub moves: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Look,
    Go(u128),
    /// One more, at the end.
    Add,
    /// Its windows go to the one before.
    Remove(u128),
    Move(isize, u128),
    /// One more, and this window goes there.
    MoveToNew(isize),
}

const SHELL: GUID = GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
const MANAGER: GUID = GUID::from_u128(0xC5E0CDCA_7B6E_41B2_9FC4_D93975CC467B);

#[interface("53F5CA0B-158F-4124-900C-057158060B27")]
unsafe trait IManager: IUnknown {
    unsafe fn count(&self, n: *mut u32) -> HRESULT;
    unsafe fn move_view(&self, view: *mut c_void, desk: *mut c_void) -> HRESULT;
    unsafe fn can_move(&self, view: *mut c_void, can: *mut i32) -> HRESULT;
    unsafe fn current(&self, desk: *mut *mut c_void) -> HRESULT;
    unsafe fn desktops(&self, all: *mut *mut c_void) -> HRESULT;
    unsafe fn adjacent(&self, from: *mut c_void, way: i32, desk: *mut *mut c_void) -> HRESULT;
    unsafe fn switch(&self, desk: *mut c_void) -> HRESULT;
    unsafe fn switch_with_front(&self, desk: *mut c_void) -> HRESULT;
    unsafe fn create(&self, desk: *mut *mut c_void) -> HRESULT;
    unsafe fn move_desk(&self, desk: *mut c_void, to: i32) -> HRESULT;
    unsafe fn remove(&self, desk: *mut c_void, fallback: *mut c_void) -> HRESULT;
}
#[interface("3F07F4BE-B107-441A-AF0F-39D82529072C")]
unsafe trait IDesk: IUnknown {
    unsafe fn is_view_visible(&self, view: *mut c_void, on: *mut i32) -> HRESULT;
    unsafe fn id(&self, id: *mut GUID) -> HRESULT;
}
#[interface("1841C6D7-4F9D-42C0-AF41-8747538F10E5")]
unsafe trait IViews: IUnknown {
    unsafe fn views(&self, all: *mut *mut c_void) -> HRESULT;
    unsafe fn views_by_order(&self, all: *mut *mut c_void) -> HRESULT;
    unsafe fn views_by_app(&self, app: PCWSTR, all: *mut *mut c_void) -> HRESULT;
    unsafe fn view_of(&self, h: HWND, view: *mut *mut c_void) -> HRESULT;
}

/// What Windows gave us on this machine.
struct Shell {
    asked: IVirtualDesktopManager,
    manager: Option<IManager>,
    views: Option<IViews>,
}
impl Shell {
    fn new() -> Option<Shell> {
        unsafe {
            let asked = CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok()?;
            let shell: Option<IServiceProvider> = CoCreateInstance(&SHELL, None, CLSCTX_LOCAL_SERVER).ok();
            let manager = shell.as_ref().and_then(|s| s.QueryService(&MANAGER).ok());
            let views = shell.as_ref().and_then(|s| s.QueryService(&IViews::IID).ok());
            Some(Shell { asked, manager, views })
        }
    }
    fn desks(&self) -> Result<Vec<(u128, IDesk)>> {
        unsafe {
            let m = self.manager.as_ref().ok_or(E_NOINTERFACE)?;
            let mut p = std::ptr::null_mut();
            m.desktops(&mut p).ok()?;
            if p.is_null() {
                return Err(E_POINTER.into());
            }
            let all = IObjectArray::from_raw(p);
            (0..all.GetCount()?)
                .map(|i| {
                    let d: IDesk = all.GetAt(i)?;
                    let mut id = GUID::zeroed();
                    d.id(&mut id).ok()?;
                    Ok((id.to_u128(), d))
                })
                .collect()
        }
    }
    fn current(&self) -> Option<u128> {
        unsafe {
            let mut p = std::ptr::null_mut();
            self.manager.as_ref()?.current(&mut p).ok().ok()?;
            if p.is_null() {
                return None;
            }
            let mut id = GUID::zeroed();
            IDesk::from_raw(p).id(&mut id).ok().ok()?;
            Some(id.to_u128())
        }
    }
    fn look(&self) -> Desks {
        let (mut ids, mut at) = match self.desks() {
            Ok(v) if !v.is_empty() => (v.into_iter().map(|d| d.0).collect::<Vec<_>>(), self.current()),
            _ => written(),
        };
        if ids.is_empty() {
            // Nothing is written down as long as there has only ever been one.
            ids.push(0);
        }
        let now = at.take().and_then(|c| ids.iter().position(|i| *i == c)).unwrap_or(0);
        let away = crate::wins::elsewhere()
            .into_iter()
            .filter_map(|h| {
                let id = unsafe { self.asked.GetWindowDesktopId(hwnd(h)) }.ok()?.to_u128();
                (id != 0 && id != ids[now]).then_some((h, id))
            })
            .collect();
        let all = ids.into_iter().map(|id| Desk { id, name: name(id) }).collect();
        Desks { all, at: now, away, moves: self.manager.is_some() && self.views.is_some() }
    }
    fn run(&self, c: &Cmd) -> Result<()> {
        let find = |all: &[(u128, IDesk)], id: u128| all.iter().position(|d| d.0 == id).ok_or(Error::from(E_INVALIDARG));
        unsafe {
            match c {
                Cmd::Look => Ok(()),
                Cmd::Go(id) => {
                    if let Ok(all) = self.desks() {
                        return self.manager.as_ref().ok_or(E_NOINTERFACE)?.switch(all[find(&all, *id)?].1.as_raw()).ok();
                    }
                    let (all, now) = written();
                    let place = |x: u128| all.iter().position(|i| *i == x);
                    if let (Some(from), Some(to)) = (now.and_then(place), place(*id)) {
                        for _ in 0..from.abs_diff(to) {
                            keys::send(&[VK_LCONTROL, VK_LWIN], if to < from { VK_LEFT } else { VK_RIGHT });
                            std::thread::sleep(std::time::Duration::from_millis(60));
                        }
                    }
                    Ok(())
                }
                Cmd::Add => match &self.manager {
                    Some(m) => {
                        let mut p = std::ptr::null_mut();
                        m.create(&mut p).ok()?;
                        if !p.is_null() {
                            drop(IDesk::from_raw(p));
                        }
                        Ok(())
                    }
                    None => {
                        keys::send(&[VK_LCONTROL, VK_LWIN], VK_D);
                        Ok(())
                    }
                },
                Cmd::Remove(id) => {
                    let all = self.desks()?;
                    let i = find(&all, *id)?;
                    let other = all.get(if i == 0 { 1 } else { i - 1 }).ok_or(E_INVALIDARG)?;
                    self.manager.as_ref().ok_or(E_NOINTERFACE)?.remove(all[i].1.as_raw(), other.1.as_raw()).ok()
                }
                Cmd::MoveToNew(h) => {
                    self.run(&Cmd::Add)?;
                    let new = self.desks()?.last().ok_or(E_FAIL)?.0;
                    self.run(&Cmd::Move(*h, new))
                }
                Cmd::Move(h, id) => {
                    let all = self.desks()?;
                    let to = &all[find(&all, *id)?].1;
                    let mut p = std::ptr::null_mut();
                    self.views.as_ref().ok_or(E_NOINTERFACE)?.view_of(hwnd(*h), &mut p).ok()?;
                    if p.is_null() {
                        return Err(E_POINTER.into());
                    }
                    let view = IUnknown::from_raw(p);
                    self.manager.as_ref().ok_or(E_NOINTERFACE)?.move_view(view.as_raw(), to.as_raw()).ok()
                }
            }
        }
    }
}

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops");
fn bytes(key: &HSTRING, value: PCWSTR) -> Option<Vec<u8>> {
    unsafe {
        let mut n = 0u32;
        RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_BINARY, None, None, Some(&mut n)).ok().ok()?;
        let mut v = vec![0u8; n as usize];
        RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_BINARY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        v.truncate(n as usize);
        Some(v)
    }
}
/// A GUID the way it lies in memory.
fn ids(b: &[u8]) -> Vec<u128> {
    let one = |c: &[u8; 16]| {
        let n = |r: std::ops::Range<usize>| c[r].iter().rev().fold(0u128, |a, b| a << 8 | *b as u128);
        n(0..4) << 96 | n(4..6) << 80 | n(6..8) << 64 | c[8..16].iter().fold(0u128, |a, b| a << 8 | *b as u128)
    };
    b.as_chunks::<16>().0.iter().map(one).collect()
}
/// What the shell has written down.
fn written() -> (Vec<u128>, Option<u128>) {
    let key = unsafe { KEY.to_hstring() };
    let all = bytes(&key, w!("VirtualDesktopIDs")).map(|b| ids(&b)).unwrap_or_default();
    let now = bytes(&key, w!("CurrentVirtualDesktop")).and_then(|b| ids(&b).first().copied());
    (all, now)
}
fn name(id: u128) -> String {
    unsafe {
        let key = HSTRING::from(format!("{}\\Desktops\\{{{:?}}}", KEY.display(), GUID::from_u128(id)));
        let (mut b, mut n) = ([0u16; 128], 256u32);
        match RegGetValueW(HKEY_CURRENT_USER, &key, w!("Name"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)).ok() {
            Ok(()) => crate::util::text(&b),
            Err(_) => String::new(),
        }
    }
}

/// The shell is another program and may take its time, so all of this happens on a thread of its own.
/// Every command is answered with how things are afterwards.
pub fn start(post: Post<Desks>) -> Sender<Cmd> {
    let (tx, rx) = channel::<Cmd>();
    thread("desks", move || {
        let mut shell: Option<Shell> = None;
        while let Ok(c) = rx.recv() {
            // Explorer may have been started anew since.
            if shell.as_ref().is_none_or(|s| s.manager.is_some() && s.desks().is_err()) {
                shell = Shell::new();
            }
            if let Some(s) = &shell {
                let _ = s.run(&c);
                post(s.look());
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_read_as_windows_writes_them() {
        let id = GUID::from_u128(0x3F07F4BE_B107_441A_AF0F_39D82529072C);
        let mut b = vec![];
        b.extend(id.data1.to_le_bytes());
        b.extend(id.data2.to_le_bytes());
        b.extend(id.data3.to_le_bytes());
        b.extend(id.data4);
        assert_eq!(ids(&[b.clone(), b].concat()), [id.to_u128(); 2]);
        assert!(ids(&[1, 2, 3]).is_empty());
    }
}
