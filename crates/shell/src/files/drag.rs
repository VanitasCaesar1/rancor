//! Files carried from window to window, ours or those of other programs.
use super::win::Ev;
use rancor_platform::util::hwnd;
use rancor_platform::{clipboard, folder};
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::UI::Shell::*;

thread_local! {
    /// What is over one of our windows right now.
    static LOAD: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    /// Whether it can be put down where it is, and whether it would be moved.
    static ANSWER: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    static KEYS: Cell<u32> = const { Cell::new(0) };
}
pub fn load() -> Vec<String> {
    LOAD.with_borrow(|l| l.clone())
}
pub fn answer(ok: bool, moves: bool) {
    ANSWER.set((ok, moves));
}
/// As everywhere in Windows: Ctrl copies, Shift moves, and otherwise things are moved on the same disk.
pub fn moves(to: &str) -> bool {
    let k = MODIFIERKEYS_FLAGS(KEYS.get());
    if k.contains(MK_CONTROL) {
        return false;
    }
    let disk = |p: &str| p.chars().take(3).collect::<String>().to_lowercase();
    k.contains(MK_SHIFT) || LOAD.with_borrow(|l| l.iter().all(|f| disk(f) == disk(to)))
}

#[implement(IDropTarget)]
struct Target {
    win: isize,
    helper: Option<IDropTargetHelper>,
}
fn files(d: &IDataObject) -> Vec<String> {
    let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut m) = d.GetData(&f) else { return vec![] };
        let v = if m.tymed == TYMED_HGLOBAL.0 as u32 { clipboard::dropped(HDROP(m.u.hGlobal.0)) } else { vec![] };
        ReleaseStgMedium(&mut m);
        v
    }
}
impl Target {
    fn over(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL) -> DROPEFFECT {
        KEYS.set(keys.0);
        ANSWER.set((false, false));
        let mut p = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(hwnd(self.win), &mut p);
        }
        if LOAD.with_borrow(|l| !l.is_empty()) {
            super::event(self.win, Ev::Drag(Some((p.x, p.y))));
        }
        match ANSWER.get() {
            (false, _) => DROPEFFECT_NONE,
            (true, true) => DROPEFFECT_MOVE,
            _ => DROPEFFECT_COPY,
        }
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        LOAD.set(d.as_ref().map(files).unwrap_or_default());
        unsafe {
            *out = self.over(keys, pt);
            if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
                let _ = h.DragEnter(hwnd(self.win), d, &POINT { x: pt.x, y: pt.y }, *out);
            }
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *out = self.over(keys, pt);
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, *out);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if let Some(h) = &self.helper {
            unsafe {
                let _ = h.DragLeave();
            }
        }
        LOAD.take();
        super::event(self.win, Ev::Drag(None));
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let how = self.over(keys, pt);
        if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
            unsafe {
                let _ = h.Drop(d, &POINT { x: pt.x, y: pt.y }, how);
            }
        }
        let mut p = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(hwnd(self.win), &mut p);
            // We do the moving. Whoever dragged them must not delete them as well.
            *out = if how == DROPEFFECT_COPY { how } else { DROPEFFECT_NONE };
        }
        let l = LOAD.take();
        if how != DROPEFFECT_NONE {
            super::event(self.win, Ev::Drop(l, how == DROPEFFECT_MOVE, p.x, p.y));
        }
        super::event(self.win, Ev::Drag(None));
        Ok(())
    }
}
pub fn accept(win: isize) {
    unsafe {
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t: IDropTarget = Target { win, helper }.into();
        let _ = RegisterDragDrop(hwnd(win), &t);
    }
}
pub fn refuse(win: isize) {
    unsafe {
        let _ = RevokeDragDrop(hwnd(win));
    }
}

#[implement(IDropSource)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if esc.as_bool() || keys.contains(MK_RBUTTON) || keys.contains(MK_MBUTTON) {
            DRAGDROP_S_CANCEL
        } else if !keys.contains(MK_LBUTTON) {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}
/// A picture to carry: its size, premultiplied pixels, and where the pointer holds it.
pub struct Image {
    pub size: (u32, u32),
    pub bgra: Vec<u8>,
    pub grip: (i32, i32),
}
/// Carry files until the button is let go. Windows reads our messages meanwhile, so nothing may be borrowed.
pub fn carry(paths: &[String], image: Option<Image>) {
    unsafe {
        let Ok(data) = folder::data(paths) else { return };
        if let Some(i) = image {
            let _ = dress(&data, i);
        }
        let source: IDropSource = Source.into();
        let mut how = DROPEFFECT_NONE;
        let _ = DoDragDrop(&data, &source, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK, &mut how);
    }
}
unsafe fn dress(d: &IDataObject, i: Image) -> Result<()> {
    unsafe {
        let h: IDragSourceHelper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
        let (w, high) = i.size;
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(high as i32), biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let b = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0)?;
        std::ptr::copy_nonoverlapping(i.bgra.as_ptr(), bits as *mut u8, i.bgra.len());
        let s = SHDRAGIMAGE { sizeDragImage: SIZE { cx: w as i32, cy: high as i32 }, ptOffset: POINT { x: i.grip.0, y: i.grip.1 }, hbmpDragImage: b, crColorKey: COLORREF(0xffffffff) };
        // It owns the picture from here on.
        h.InitializeFromBitmap(&s, d).inspect_err(|_| {
            let _ = DeleteObject(b.into());
        })
    }
}
