//! A window full of live pictures that fly: the compositor moves them on its own, so nothing here
//! has to keep up with the screen. Everything is in pixels of the window.
use crate::thumbs::live;
use crate::{Bitmap, Gfx, Painter};
use rancor_motion::{Animated, Spring};
use rancor_shapes::color::Color;
use rancor_shapes::{rect, Rect};
use std::rc::Rc;
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_numerics::Matrix3x2;

pub struct Stage {
    win: HWND,
    gfx: Rc<Gfx>,
    dev: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    root: IDCompositionVisual2,
}

/// Something on it, with a size of its own that it keeps: only its place, its scale and how much it
/// can be seen through change.
pub struct Actor {
    outer: IDCompositionVisual2,
    scale: IDCompositionScaleTransform,
    sight: IDCompositionEffectGroup,
    /// What is in it, cut off at round corners.
    page: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
    dev: IDCompositionDesktopDevice,
    root: IDCompositionVisual2,
    pub size: (f32, f32),
    x: Animated,
    y: Animated,
    k: Animated,
    alpha: Animated,
    /// The corners, as large as they are seen.
    round: f32,
    pictures: Vec<isize>,
    line: Option<IDCompositionVisual2>,
}

fn moved(k: (f32, f32), x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { M11: k.0, M12: 0.0, M21: 0.0, M22: k.1, M31: x, M32: y }
}
/// The way of a spring in pieces the compositor understands. `None` when there is no way to go.
fn way(dev: &IDCompositionDesktopDevice, a: &Animated, now: Instant) -> Result<Option<IDCompositionAnimation>> {
    let (x0, v0) = a.at(now);
    let to = a.target();
    if a.settled(now) || (x0 - to).abs() < 1e-5 && v0.abs() < 1e-4 {
        return Ok(None);
    }
    let (s, all) = (a.spring, a.spring.settle(0.0005));
    let n = 24;
    unsafe {
        let c = dev.CreateAnimation()?;
        let h = all / n as f32;
        let (mut p, mut v) = (x0, v0);
        for i in 0..n {
            let (q, w) = s.sample(x0, v0, to, (i + 1) as f32 * h);
            let d = (q - p) / h;
            c.AddCubic((i as f32 * h) as f64, p, v, (3.0 * d - 2.0 * v - w) / h, (v + w - 2.0 * d) / (h * h))?;
            (p, v) = (q, w);
        }
        c.End(all as f64, to)?;
        Ok(Some(c))
    }
}

impl Stage {
    pub fn new(gfx: &Rc<Gfx>, win: isize) -> Result<Stage> {
        unsafe {
            let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
            let win = HWND(win as _);
            let _target = dev.CreateTargetForHwnd(win, false)?;
            let root = dev.CreateVisual()?;
            _target.SetRoot(&root)?;
            Ok(Stage { win, gfx: gfx.clone(), dev, _target, root })
        }
    }
    /// Everything that was changed since the last time happens in the same frame.
    pub fn commit(&self) {
        unsafe {
            let _ = self.dev.Commit();
        }
    }
    /// Something empty of this size, not yet to be seen.
    pub fn actor(&self, size: (f32, f32)) -> Result<Actor> {
        unsafe {
            let (outer, page) = (self.dev.CreateVisual()?, self.dev.CreateVisual()?);
            let (scale, sight, clip) = (self.dev.CreateScaleTransform()?, self.dev.CreateEffectGroup()?, self.dev.CreateRectangleClip()?);
            outer.SetTransform(&scale)?;
            outer.SetEffect(&sight)?;
            page.SetClip(&clip)?;
            outer.AddVisual(&page, false, None)?;
            let mut a = Actor {
                outer,
                scale,
                sight,
                page,
                clip,
                dev: self.dev.clone(),
                root: self.root.clone(),
                size,
                x: Animated::new(0.0),
                y: Animated::new(0.0),
                k: Animated::new(1.0),
                alpha: Animated::new(0.0),
                round: 0.0,
                pictures: vec![],
                line: None,
            };
            a.resize(size, 0.0)?;
            a.fade(Instant::now(), 0.0, None)?;
            self.root.AddVisual(&a.outer, false, None)?;
            Ok(a)
        }
    }
    /// Put a live picture of a window into something. Answers how large the window is.
    pub fn picture(&self, into: &mut Actor, source: isize, at: (f32, f32), k: f32) -> Result<(f32, f32)> {
        let (id, v, size) = live(self.win, HWND(source as _), &self.dev)?;
        into.pictures.push(id);
        unsafe {
            let holder = self.dev.CreateVisual()?;
            holder.AddVisual(&v, false, None)?;
            holder.SetTransform2(&moved((k, k), at.0, at.1))?;
            into.page.AddVisual(&holder, false, None)?;
        }
        Ok(size)
    }
    /// Something painted, `size` as it is painted, `scale` pixels each.
    fn surface(&self, size: (f32, f32), scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<IDCompositionSurface> {
        unsafe {
            let (w, h) = ((size.0 * scale).ceil().max(1.0) as u32, (size.1 * scale).ceil().max(1.0) as u32);
            let s = self.dev.CreateSurfaceFactory(&self.gfx.device())?.CreateSurface(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = s.BeginDraw(None, &mut at)?;
            dc.SetDpi(96.0, 96.0);
            let base = moved((scale, scale), at.x as f32, at.y as f32);
            dc.SetTransform(&base);
            dc.Clear(None);
            draw(&mut Painter::new(&dc, &self.gfx, base, scale, size));
            s.EndDraw()?;
            Ok(s)
        }
    }
    /// Paint on something, instead of what was painted there before. It gets the size of the painting.
    pub fn paint(&self, on: &mut Actor, size: (f32, f32), scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let s = self.surface(size, scale, draw)?;
        unsafe {
            on.page.SetContent(&s)?;
        }
        on.resize(((size.0 * scale).ceil(), (size.1 * scale).ceil()), on.round)
    }
    /// Fill it with one colour.
    pub fn tint(&self, on: &mut Actor, c: Color) -> Result<()> {
        // More than a pixel, so that its edges do not get soft.
        let s = self.surface((8.0, 8.0), 1.0, |p| p.fill(p.area().inset(-4.0, -4.0), 0.0, c))?;
        unsafe {
            let v = self.dev.CreateVisual()?;
            v.SetContent(&s)?;
            v.SetTransform2(&moved((1000.0, 1000.0), -100.0, -100.0))?;
            on.page.RemoveAllVisuals()?;
            on.page.AddVisual(&v, false, None)
        }
    }
    /// A soft shadow behind it, `wide` pixels of its own size.
    pub fn shade(&self, on: &Actor, wide: f32, dark: f32) -> Result<()> {
        let (w, h) = on.size;
        let k = 72.0 / w.max(h);
        let (tw, th) = (((w + 2.0 * wide) * k).ceil().max(4.0), ((h + 2.0 * wide) * k).ceil().max(4.0));
        let b = shadow(tw as u32, th as u32, wide * k, dark);
        let s = self.surface((tw, th), 1.0, |p| p.image(&b, p.area(), 0.0, 1.0))?;
        unsafe {
            let v = self.dev.CreateVisual()?;
            v.SetContent(&s)?;
            v.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            v.SetTransform2(&moved(((w + 2.0 * wide) / tw, (h + 2.0 * wide) / th), -wide, -wide * 0.72))?;
            on.outer.AddVisual(&v, true, None)
        }
    }
    /// A line around it, `wide` pixels as it is seen, between it and its shadow.
    pub fn outline(&self, on: &mut Actor, c: Color, wide: f32) -> Result<()> {
        on.plain()?;
        let mut a = self.actor(on.size)?;
        self.tint(&mut a, c)?;
        let k = on.k.target().max(0.001);
        unsafe {
            self.root.RemoveVisual(&a.outer)?;
            a.outer.RemoveVisual(&a.page)?;
            a.clip.SetLeft2(-wide / k)?;
            a.clip.SetTop2(-wide / k)?;
            a.clip.SetRight2(on.size.0 + wide / k)?;
            a.clip.SetBottom2(on.size.1 + wide / k)?;
            a.corners((on.round + wide) / k)?;
            on.outer.AddVisual(&a.page, false, &on.page)?;
        }
        on.line = Some(a.page.clone());
        Ok(())
    }
    /// Above all others, or right below one of them.
    pub fn order(&self, a: &Actor, below: Option<&Actor>) -> Result<()> {
        unsafe {
            self.root.RemoveVisual(&a.outer)?;
            match below {
                Some(b) => self.root.AddVisual(&a.outer, false, &b.outer),
                None => self.root.AddVisual(&a.outer, false, None),
            }
        }
    }
}

/// A soft black box: what a box blur leaves of a rectangle `wide` inside this picture.
fn shadow(w: u32, h: u32, wide: f32, dark: f32) -> Rc<Bitmap> {
    // How much of the way from outside to inside, `d` inside the edge.
    let soft = |d: f32| {
        let t = (d / (2.0 * wide.max(0.01)) + 0.5).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let along = |i: u32, n: u32| {
        let at = i as f32 + 0.5;
        soft(at - wide) * soft(n as f32 - wide - at)
    };
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            px.extend([0, 0, 0, (along(x, w) * along(y, h) * dark * 255.0) as u8]);
        }
    }
    Bitmap::new(w, h, px)
}

impl Actor {
    /// Where it is on its way to.
    pub fn at(&self) -> Rect {
        let k = self.k.target();
        rect(self.x.target(), self.y.target(), self.size.0 * k, self.size.1 * k)
    }
    /// What it needs to be there and nowhere else: it is fitted by its width.
    pub fn go(&mut self, now: Instant, to: Rect, spring: Option<Spring>) -> Result<()> {
        let was = self.k.value(now);
        // At its own size it lies on whole pixels, or it would look soft.
        let k = to.w / self.size.0.max(1.0);
        let to = if (k - 1.0).abs() < 0.008 { rect(to.x.round(), to.y.round(), self.size.0, to.h) } else { to };
        self.x.go(now, to.x, spring);
        self.y.go(now, to.y, spring);
        self.k.go(now, to.w / self.size.0.max(1.0), spring);
        unsafe {
            match way(&self.dev, &self.x, now)? {
                Some(a) => self.outer.SetOffsetX(&a)?,
                None => self.outer.SetOffsetX2(to.x)?,
            }
            match way(&self.dev, &self.y, now)? {
                Some(a) => self.outer.SetOffsetY(&a)?,
                None => self.outer.SetOffsetY2(to.y)?,
            }
            match way(&self.dev, &self.k, now)? {
                Some(a) => {
                    self.scale.SetScaleX(&a)?;
                    self.scale.SetScaleY(&a)?;
                }
                None => {
                    self.scale.SetScaleX2(self.k.target())?;
                    self.scale.SetScaleY2(self.k.target())?;
                }
            }
        }
        if (was - self.k.target()).abs() > 1e-4 {
            self.corners(self.round)?;
        }
        Ok(())
    }
    /// Exactly there at once, as large as the box: what is in it is cut off or shows more, and is never scaled.
    pub fn lie(&mut self, now: Instant, r: Rect) -> Result<()> {
        self.resize((r.w.max(0.0), r.h.max(0.0)), self.round)?;
        for (a, to) in [(&mut self.x, r.x), (&mut self.y, r.y), (&mut self.k, 1.0)] {
            a.go(now, to, None);
        }
        unsafe {
            self.outer.SetOffsetX2(r.x)?;
            self.outer.SetOffsetY2(r.y)?;
            self.scale.SetScaleX2(1.0)?;
            self.scale.SetScaleY2(1.0)
        }
    }
    pub fn fade(&mut self, now: Instant, to: f32, spring: Option<Spring>) -> Result<()> {
        self.alpha.go(now, to, spring);
        unsafe {
            match way(&self.dev, &self.alpha, now)? {
                Some(a) => self.sight.SetOpacity(&a),
                None => self.sight.SetOpacity2(to),
            }
        }
    }
    /// Without the line around it.
    pub fn plain(&mut self) -> Result<()> {
        match self.line.take() {
            Some(v) => unsafe { self.outer.RemoveVisual(&v) },
            None => Ok(()),
        }
    }
    pub fn seen(&self) -> bool {
        self.alpha.target() > 0.0
    }
    /// Round corners as they are to be seen at the end of its way.
    pub fn corners(&mut self, r: f32) -> Result<()> {
        self.round = r;
        let q = r / self.k.target().max(0.001);
        let c = &self.clip;
        unsafe {
            c.SetTopLeftRadiusX2(q)?;
            c.SetTopLeftRadiusY2(q)?;
            c.SetTopRightRadiusX2(q)?;
            c.SetTopRightRadiusY2(q)?;
            c.SetBottomLeftRadiusX2(q)?;
            c.SetBottomLeftRadiusY2(q)?;
            c.SetBottomRightRadiusX2(q)?;
            c.SetBottomRightRadiusY2(q)
        }
    }
    pub fn resize(&mut self, size: (f32, f32), round: f32) -> Result<()> {
        self.size = size;
        unsafe {
            self.clip.SetLeft2(0.0)?;
            self.clip.SetTop2(0.0)?;
            self.clip.SetRight2(size.0)?;
            self.clip.SetBottom2(size.1)?;
        }
        self.corners(round)
    }
}
impl Drop for Actor {
    fn drop(&mut self) {
        unsafe {
            let _ = self.root.RemoveVisual(&self.outer);
            for id in &self.pictures {
                let _ = DwmUnregisterThumbnail(*id);
            }
        }
    }
}
