//! The first run, over the whole screen: three claws tear the desktop open, and the name falls into the gap.
//! It lies under the windows of the bar, so the glass of the welcome has something to bend, and whatever is chosen
//! there is seen at once. Everything that moves is moved by the compositor.
use crate::win;
use rancor_compose::glass::{ease, fade, go, put, scale, span};
use rancor_compose::{Bitmap, Gfx, Layer};
use rancor_core::color::{rgb, Color};
use rancor_core::rect;
use rancor_motion::{Motion, Spring};
use rancor_platform::image;
use rancor_platform::util::{hwnd, Monitor};
use std::cell::OnceCell;
use std::f32::consts::PI;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

const WORLD: &[u8] = include_bytes!("../art/world.jpg");
const WORD: &[u8] = include_bytes!("../art/word.jpg");
const MASK: &[u8] = include_bytes!("../art/mask.png");
const SHADOW: &[u8] = include_bytes!("../art/shadow.png");
/// Where one letter ends and the next begins in the picture of the name.
const CUTS: [f32; 7] = [0.0, 240.0, 492.0, 788.0, 1034.0, 1282.0, 1528.0];
/// How much room the shadow has around the letters, in pixels of their picture.
const ROOM: f32 = 96.0;
/// The claws lean like the ones of the mark.
const LEAN: f32 = 27.0 * PI / 180.0;
/// How long until nothing is left of the desktop, until the name stands, and until everything is gone again.
/// The colour of the world, for whatever takes its colour from the wallpaper.
pub const EMBER: Color = rgb(0xff8a4c);
pub const COVERED: Duration = Duration::from_millis(860);
pub const NAMED: Duration = Duration::from_millis(1250);
pub const GONE: Duration = Duration::from_millis(760);

pub struct Intro {
    pub win: isize,
    /// The screen it covers, and what glass on that screen has behind it.
    pub on: Monitor,
    pub wall: Option<Rc<Bitmap>>,
    size: (f32, f32),
    compositor: Compositor,
    /// What is seen in the marks of the claws, and the light along their edges.
    claws: Vec<CompositionEllipseGeometry>,
    rims: Vec<CompositionEllipseGeometry>,
    all: ContainerVisual,
    word: ContainerVisual,
    motion: Motion,
    step: Option<u8>,
    pub leaving: bool,
    _target: DesktopWindowTarget,
    _layers: [Layer; 3],
}

impl Drop for Intro {
    fn drop(&mut self) {
        win::destroy(self.win);
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
fn bitmap(p: image::Pixels) -> Rc<Bitmap> {
    Bitmap::new(p.w, p.h, p.bgra)
}
/// The letters: a photo knows no transparency, so that comes from a second picture.
fn letters() -> Result<image::Pixels> {
    let (mut p, m) = (image::decode(WORD, 0)?, image::decode(MASK, 0)?);
    for (q, a) in p.bgra.as_chunks_mut::<4>().0.iter_mut().zip(m.bgra.as_chunks::<4>().0) {
        *q = [q[0], q[1], q[2], 255].map(|v| (v as u16 * a[0] as u16 / 255) as u8);
    }
    Ok(p)
}
fn shadow() -> Result<image::Pixels> {
    let mut p = image::decode(SHADOW, 0)?;
    for q in p.bgra.as_chunks_mut::<4>().0 {
        *q = [0, 0, 0, q[0]];
    }
    Ok(p)
}
/// A small copy of the world, for pictures of what can be chosen.
pub fn small() -> Option<Rc<Bitmap>> {
    thread_local!(static SMALL: OnceCell<Option<Rc<Bitmap>>> = const { OnceCell::new() });
    SMALL.with(|s| s.get_or_init(|| image::decode(WORLD, 640).ok().map(bitmap)).clone())
}

/// The world as the glass of the bar wants it: small, blurred, and cropped the way it is shown.
fn blurred(m: &Monitor) -> Option<Rc<Bitmap>> {
    let p = image::decode(WORLD, 480).ok()?;
    let (w, h, pw, ph) = (m.w as f32, m.h as f32, p.w as f32, p.h as f32);
    let k = (pw / w).min(ph / h);
    let (cw, ch) = (w * k, h * k);
    let mut p = p.cut(rect((pw - cw) / 2.0, (ph - ch) / 2.0, cw, ch)).shrink((m.w / 8).max(1) as u32, (m.h / 8).max(1) as u32);
    p.blur(9);
    Some(bitmap(p))
}

/// One number through several places: when, where to.
fn frames(o: &impl Interface, name: &HSTRING, way: &[(f32, f32)], time: Duration, after: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    let soft = ease(&c)?;
    for (t, v) in way {
        a.InsertKeyFrameWithEasingFunction(*t, *v, &soft)?;
    }
    a.SetDuration(span(time))?;
    a.SetDelayTime(span(after))?;
    a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    o.StartAnimation(name, &a)
}

impl Intro {
    pub fn new(gfx: &Rc<Gfx>, m: &Monitor, motion: Motion) -> Result<Intro> {
        let win = win::board(m.x, m.y, m.w, m.h)?;
        Self::fill(gfx, m, motion, win).inspect_err(|_| win::destroy(win))
    }
    fn fill(gfx: &Rc<Gfx>, m: &Monitor, motion: Motion, win: isize) -> Result<Intro> {
        let c = gfx.compositor.clone();
        let (w, h) = (m.w as f32, m.h as f32);
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(win), true)? };
        let paint = |p: image::Pixels| -> Result<Layer> {
            let (b, l) = (bitmap(p), gfx.layer()?);
            let (w, h) = (b.w as f32, b.h as f32);
            l.paint(w, h, 1.0, |p| p.image(&b, rect(0.0, 0.0, w, h), 0.0, 1.0))?;
            l.stretch()?;
            Ok(l)
        };
        let layers = [paint(image::decode(WORLD, 0)?)?, paint(letters()?)?, paint(shadow()?)?];
        let fit = layers[0].brush();
        fit.SetStretch(CompositionStretch::UniformToFill)?;
        fit.SetHorizontalAlignmentRatio(0.5)?;
        fit.SetVerticalAlignmentRatio(0.5)?;

        let all = c.CreateContainerVisual()?;
        target.SetRoot(&all)?;
        let screen = Vector2 { X: w, Y: h };
        all.SetSize(screen)?;
        let mid = Vector2 { X: w / 2.0, Y: h / 2.0 };
        // How far the screen reaches along the claws and across them.
        let (sin, cos) = LEAN.sin_cos();
        let (across, along) = ((w * cos + h * sin) / 2.0, (w * sin + h * cos) / 2.0);
        let gap = across * 2.0 / 3.0;
        let (mut claws, mut rims) = (vec![], vec![]);
        let light = c.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: 255, G: 226, B: 186 })?;
        for edge in [true, false] {
            for i in -1..=1 {
                let one = c.CreateEllipseGeometry()?;
                one.SetCenter(Vector2 { X: mid.X + i as f32 * gap, Y: mid.Y })?;
                if edge {
                    let (v, s) = (c.CreateShapeVisual()?, c.CreateSpriteShapeWithGeometry(&one)?);
                    v.SetSize(screen)?;
                    s.SetFillBrush(&light)?;
                    s.SetCenterPoint(mid)?;
                    s.SetRotationAngle(LEAN)?;
                    v.Shapes()?.Append(&s)?;
                    all.Children()?.InsertAtTop(&v)?;
                    rims.push(one);
                } else {
                    let (hole, v) = (c.CreateContainerVisual()?, c.CreateSpriteVisual()?);
                    let clip = c.CreateGeometricClipWithGeometry(&one)?;
                    clip.SetCenterPoint(mid)?;
                    clip.SetRotationAngle(LEAN)?;
                    hole.SetSize(screen)?;
                    hole.SetClip(&clip)?;
                    // A little larger than the screen, so that a shake shows no edge.
                    v.SetSize(Vector2 { X: w + 60.0, Y: h + 60.0 })?;
                    v.SetOffset(Vector3 { X: -30.0, Y: -30.0, Z: 0.0 })?;
                    v.SetCenterPoint(Vector3 { X: mid.X + 30.0, Y: mid.Y + 30.0, Z: 0.0 })?;
                    v.SetBrush(fit)?;
                    if !motion.reduced {
                        for n in [h!("Scale.X"), h!("Scale.Y")] {
                            frames(&v, n, &[(0.0, 1.2), (1.0, 1.0)], ms(9000), Duration::ZERO)?;
                        }
                    }
                    hole.Children()?.InsertAtTop(&v)?;
                    all.Children()?.InsertAtTop(&hole)?;
                    claws.push(one);
                }
            }
        }

        // The name.
        let word = c.CreateContainerVisual()?;
        let k = (w * 0.76 / CUTS[6]).min(h * 0.34 / 421.0);
        let (ww, wh) = (CUTS[6] * k, 421.0 * k);
        word.SetSize(Vector2 { X: ww, Y: wh })?;
        word.SetOffset(Vector3 { X: (w - ww) / 2.0, Y: h * 0.36 - wh / 2.0, Z: 0.0 })?;
        word.SetCenterPoint(Vector3 { X: ww / 2.0, Y: wh / 2.0, Z: 0.0 })?;
        let dark = c.CreateSpriteVisual()?;
        dark.SetSize(Vector2 { X: ww + 2.0 * ROOM * k, Y: wh + 2.0 * ROOM * k })?;
        dark.SetOffset(Vector3 { X: -ROOM * k, Y: (-ROOM + 26.0) * k, Z: 0.0 })?;
        dark.SetBrush(layers[2].brush())?;
        word.Children()?.InsertAtTop(&dark)?;
        let lands = |i: usize| COVERED - ms(330) + ms(75 * i as u64);
        fade(&dark, Some(0.0), 0.75, ms(500), if motion.reduced { Duration::ZERO } else { lands(4) })?;
        for i in 0..6 {
            let v = c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: ww, Y: wh })?;
            v.SetBrush(layers[1].brush())?;
            let clip = c.CreateInsetClip()?;
            clip.SetLeftInset(CUTS[i] * k)?;
            clip.SetRightInset((CUTS[6] - CUTS[i + 1]) * k)?;
            v.SetClip(&clip)?;
            v.SetCenterPoint(Vector3 { X: (CUTS[i] + CUTS[i + 1]) / 2.0 * k, Y: wh / 2.0, Z: 0.0 })?;
            if !motion.reduced {
                // Each one comes from close to the eye and hits hard.
                fade(&v, Some(0.0), 1.0, ms(110), lands(i))?;
                scale(&v, Some(2.3), 1.0, Some(Spring::new(26.0, 0.66)), lands(i))?;
                go(&v, h!("Offset.Y"), Some(-h * 0.1), 0.0, Some(Spring::new(26.0, 0.8)), lands(i))?;
            }
            word.Children()?.InsertAtTop(&v)?;
        }
        all.Children()?.InsertAtTop(&word)?;

        let it = Intro { win, on: m.clone(), wall: blurred(m), size: (w, h), compositor: c, claws, rims, all, word, motion, step: None, leaving: false, _target: target, _layers: layers };
        // Long enough that the claws are still wide where they leave the screen.
        let (long, slit) = (along * 1.55, h * 0.026);
        let wide = gap / 2.0 / (1.0 - (1.0f32 / 1.55).powi(2)).sqrt() * 1.16;
        if motion.reduced {
            for g in &it.claws {
                put(g, h!("Radius.X"), wide)?;
                put(g, h!("Radius.Y"), long)?;
            }
            fade(&it.all, Some(0.0), 1.0, ms(260), Duration::ZERO)?;
        } else {
            for (set, more) in [(&it.rims, 3.0), (&it.claws, 0.0)] {
                for (n, g) in set.iter().enumerate() {
                    // From the right to the left, as a right hand strikes.
                    let after = ms(90 * (2 - n as u64));
                    frames(g, h!("Radius.Y"), &[(0.0, 0.0), (1.0, long)], ms(300), after)?;
                    frames(g, h!("Center.Y"), &[(0.0, h / 2.0 - long), (1.0, h / 2.0)], ms(300), after)?;
                    frames(g, h!("Radius.X"), &[(0.0, 0.0), (0.24, slit + more), (0.5, slit * 1.35 + more), (1.0, wide + more)], COVERED - ms(180), after)?;
                }
            }
            it.shake(ms(60), h * 0.012, 5)?;
            it.shake(lands(0) + ms(80), h * 0.008, 9)?;
        }
        Ok(it)
    }
    /// The whole picture trembles and comes to rest.
    fn shake(&self, after: Duration, by: f32, times: usize) -> Result<()> {
        for (name, phase) in [(h!("Offset.X"), 0.0), (h!("Offset.Y"), 1.7)] {
            let o: CompositionObject = if after > ms(200) { self.word.Parent()?.cast()? } else { self.all.cast()? };
            let a = self.compositor.CreateScalarKeyFrameAnimation()?;
            for i in 0..=times {
                let t = i as f32 / times as f32;
                a.InsertKeyFrame(t, (i as f32 * 2.4 + phase).sin() * by * (1.0 - t))?;
            }
            a.SetDuration(span(ms(46 * times as u64)))?;
            a.SetDelayTime(span(after))?;
            o.StartAnimation(name, &a)?;
        }
        Ok(())
    }
    /// Which question is asked: the name makes room for all but the first.
    pub fn at(&mut self, step: u8) {
        let before = self.step.replace(step);
        if self.leaving || before.is_some_and(|b| (b == 0) == (step == 0)) || before.is_none() && step == 0 {
            return;
        }
        let (h, on) = (self.size.1, Some(Spring::new(13.0, 0.78)).filter(|_| !self.motion.reduced));
        let tall = self.word.Size().map_or(0.0, |s| s.Y);
        let (k, y) = if step == 0 { (1.0, 0.36) } else { (0.3, 0.115) };
        let _ = scale(&self.word, None, k, on, Duration::ZERO);
        let _ = go(&self.word, h!("Offset.Y"), None, h * y - tall / 2.0, on, Duration::ZERO);
    }
    /// The marks close again, and the desktop is back. It is all over after `GONE`.
    pub fn leave(&mut self) {
        if std::mem::replace(&mut self.leaving, true) {
            return;
        }
        let _ = fade(&self.word, None, 0.0, ms(170), Duration::ZERO);
        if self.motion.reduced {
            let _ = fade(&self.all, None, 0.0, ms(260), Duration::ZERO);
            return;
        }
        let _ = scale(&self.word, None, 1.5, Some(Spring::new(12.0, 1.0)), Duration::ZERO);
        let slit = self.size.1 * 0.03;
        for (set, more) in [(&self.rims, 3.0), (&self.claws, 0.0)] {
            for (n, g) in set.iter().enumerate() {
                let a = (|| {
                    let a = self.compositor.CreateScalarKeyFrameAnimation()?;
                    let soft = ease(&self.compositor)?;
                    a.InsertKeyFrameWithEasingFunction(0.62, slit + more, &soft)?;
                    a.InsertKeyFrameWithEasingFunction(1.0, 0.0, &soft)?;
                    a.SetDuration(span(GONE - ms(140)))?;
                    a.SetDelayTime(span(ms(45 * n as u64)))?;
                    g.StartAnimation(h!("Radius.X"), &a)
                })();
                if a.is_err() {
                    win::visible(self.win, false);
                }
            }
        }
    }
}
