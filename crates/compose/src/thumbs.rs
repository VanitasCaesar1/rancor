//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use crate::{Bitmap, Gfx};
use rancor_shapes::Rect;
use std::ffi::c_void;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::Matrix3x2;

const ENABLE_3D: u32 = 0x400_0000;
type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

/// A live picture of a window as something to be put anywhere, its number, and how large the window is.
pub(crate) fn live(win: HWND, source: HWND, dev: &IDCompositionDesktopDevice) -> Result<(isize, IDCompositionVisual2, (f32, f32))> {
    unsafe {
        let f = shared().ok_or(E_NOTIMPL)?;
        // Only the plain kind says how large the window is.
        let plain = DwmRegisterThumbnail(win, source)?;
        let size = DwmQueryThumbnailSourceSize(plain);
        let _ = DwmUnregisterThumbnail(plain);
        let size = size?;
        if size.cx <= 0 || size.cy <= 0 {
            return Err(E_INVALIDARG.into());
        }
        let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
            rcDestination: whole,
            rcSource: whole,
            opacity: 255,
            fVisible: true.into(),
            ..Default::default()
        };
        let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
        f(win, source, 2, &p, dev.as_raw(), &mut v, &mut id).ok()?;
        if v.is_null() {
            return Err(E_POINTER.into());
        }
        let v = IUnknown::from_raw(v).cast().inspect_err(|_| {
            let _ = DwmUnregisterThumbnail(id);
        })?;
        Ok((id, v, (size.cx as f32, size.cy as f32)))
    }
}

/// A window and where its picture goes, in pixels of our window. It is fitted inside its place.
#[derive(Clone)]
pub struct Shot {
    pub source: isize,
    pub at: Rect,
    pub radius: f32,
    /// Something small on top of it, in a corner.
    pub mark: Option<(Rc<Bitmap>, Rect)>,
}
impl PartialEq for Shot {
    fn eq(&self, o: &Self) -> bool {
        let mark = |s: &Shot| s.mark.as_ref().map(|m| (Rc::as_ptr(&m.0), m.1));
        (self.source, self.at, self.radius) == (o.source, o.at, o.radius) && mark(self) == mark(o)
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
}

struct Pic {
    is: Shot,
    /// How large the window is.
    size: (f32, f32),
    id: isize,
    /// Only with rounded corners.
    page: Option<IDCompositionVisual2>,
    mark: Option<(IDCompositionVisual2, f32)>,
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![] }
    }
    fn tree(&mut self) -> Option<&Tree> {
        if self.tree.is_none() {
            self.tree = unsafe {
                (|| -> Result<Tree> {
                    let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                    let _target = dev.CreateTargetForHwnd(self.win, true)?;
                    let host = dev.CreateVisual()?;
                    _target.SetRoot(&host)?;
                    Ok(Tree { dev, host, _target })
                })()
                .ok()
            };
        }
        self.tree.as_ref()
    }
    /// Show exactly these.
    pub fn show(&mut self, gfx: &Gfx, list: &[Shot]) {
        if self.shown.len() == list.len() && self.shown.iter().zip(list).all(|(a, b)| a.is == *b) {
            return;
        }
        let mut old = std::mem::take(&mut self.shown);
        for s in list {
            // Starting over makes it blink, so one that is there already only moves.
            let same = |p: &Pic| {
                let mark = |s: &Shot| s.mark.as_ref().map(|m| Rc::as_ptr(&m.0));
                p.is.source == s.source && mark(&p.is) == mark(s) && (p.is.radius / p.is.at.h - s.radius / s.at.h).abs() < 0.02
            };
            let pic = match old.iter().position(same) {
                Some(i) => Some(old.remove(i).moved(s)),
                None => self.add(gfx, s),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.drop_pic(p);
        }
        self.commit();
    }
    fn commit(&self) {
        if let Some(t) = &self.tree {
            unsafe {
                let _ = t.dev.Commit();
            }
        }
    }
    pub fn clear(&mut self) {
        if self.shown.is_empty() {
            return;
        }
        for p in std::mem::take(&mut self.shown) {
            self.drop_pic(p);
        }
        self.commit();
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            for v in p.page.into_iter().chain(p.mark.map(|m| m.0)) {
                if let Some(t) = &self.tree {
                    let _ = t.host.RemoveVisual(&v);
                }
            }
        }
    }
    fn add(&mut self, gfx: &Gfx, is: &Shot) -> Option<Pic> {
        let win = self.win;
        let source = HWND(is.source as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let mut pic = Pic { is: is.clone(), size: (size.cx as f32, size.cy as f32), id: plain, page: None, mark: None };
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            if let (Some(f), Some(t)) = (shared(), self.tree()) {
                let p = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                    rcDestination: whole,
                    rcSource: whole,
                    opacity: 255,
                    fVisible: true.into(),
                    ..Default::default()
                };
                let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                    let v = IUnknown::from_raw(v);
                    if let Ok(page) = place(t, &v, pic.size, is.radius / pic.fills().1) {
                        let _ = DwmUnregisterThumbnail(plain);
                        (pic.id, pic.page) = (id, Some(page));
                        pic.mark = is.mark.as_ref().and_then(|(b, r)| Some((mark(gfx, t, b, r.w).ok()?, r.w)));
                    } else {
                        let _ = DwmUnregisterThumbnail(id);
                    }
                }
            }
            pic.put();
            Some(pic)
        }
    }
}

impl Pic {
    fn moved(mut self, to: &Shot) -> Pic {
        self.is = to.clone();
        self.put();
        self
    }
    /// The part of its place that it fills, and how much smaller it is than the window.
    fn fills(&self) -> (Rect, f32) {
        let ((w, h), at) = (self.size, self.is.at);
        let k = (at.w / w).min(at.h / h).min(1.0);
        (at.center(w * k, h * k), k)
    }
    fn put(&self) {
        let (q, k) = self.fills();
        let to = |k: f32, x: f32, y: f32| Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: y };
        unsafe {
            let _ = match &self.page {
                Some(v) => v.SetTransform2(&to(k, q.x, q.y)),
                None => {
                    let to = RECT { left: q.x.round() as i32, top: q.y.round() as i32, right: q.right().round() as i32, bottom: q.bottom().round() as i32 };
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
                    DwmUpdateThumbnailProperties(self.id, &p)
                }
            };
            if let (Some((v, was)), Some((_, r))) = (&self.mark, &self.is.mark) {
                let _ = v.SetTransform2(&to(r.w / was, r.x, r.y));
            }
        }
    }
}

/// A small picture that lies on a window. It is made with room to grow.
fn mark(gfx: &Gfx, t: &Tree, b: &Bitmap, w: f32) -> Result<IDCompositionVisual2> {
    unsafe {
        const MORE: f32 = 2.0;
        let n = (w * MORE).ceil() as u32;
        let s = t.dev.CreateSurfaceFactory(&gfx.device())?.CreateSurface(n, n, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
        let mut at = POINT::default();
        let dc: ID2D1DeviceContext = s.BeginDraw(None, &mut at)?;
        dc.SetDpi(96.0, 96.0);
        dc.Clear(None);
        gfx.on(&dc, (at.x as f32, at.y as f32), n as f32, |p| p.image_fit(b, p.area(), 1.0));
        s.EndDraw()?;
        // One visual for the size it was made with, one that is moved.
        let (inner, outer) = (t.dev.CreateVisual()?, t.dev.CreateVisual()?);
        inner.SetContent(&s)?;
        inner.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
        inner.SetTransform2(&Matrix3x2 { M11: 1.0 / MORE, M12: 0.0, M21: 0.0, M22: 1.0 / MORE, M31: 0.0, M32: 0.0 })?;
        outer.AddVisual(&inner, false, None)?;
        t.host.AddVisual(&outer, false, None)?;
        Ok(outer)
    }
}

fn place(t: &Tree, v: &IUnknown, size: (f32, f32), q: f32) -> Result<IDCompositionVisual2> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(size.0)?;
        clip.SetBottom2(size.1)?;
        clip.SetTopLeftRadiusX2(q)?;
        clip.SetTopLeftRadiusY2(q)?;
        clip.SetTopRightRadiusX2(q)?;
        clip.SetTopRightRadiusY2(q)?;
        clip.SetBottomLeftRadiusX2(q)?;
        clip.SetBottomLeftRadiusY2(q)?;
        clip.SetBottomRightRadiusX2(q)?;
        clip.SetBottomRightRadiusY2(q)?;
        let page = t.dev.CreateVisual()?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        t.host.AddVisual(&page, false, None)?;
        Ok(page)
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear();
    }
}
