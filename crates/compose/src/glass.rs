//! A piece of glass: backdrop, tint, rim, shadow and content that all follow one shape.
//!
//! The shape is five numbers in one property set. Springs run on those numbers inside the
//! compositor, and everything else is an expression of them, so no part can lag behind another.
use crate::effect::Effect;
use crate::gfx::Gfx;
use rancor_motion::{Animated, Spring};
use rancor_shapes::color::{Color, Palette};
use rancor_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub fn ui_color(c: Color) -> windows::UI::Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    windows::UI::Color { A: q(c.a), R: q(c.r), G: q(c.g), B: q(c.b) }
}
pub fn single(v: f32) -> Result<IReference<f32>> {
    PropertyValue::CreateSingle(v)?.cast()
}
pub fn span(d: Duration) -> TimeSpan {
    TimeSpan { Duration: (d.as_nanos() / 100) as i64 }
}

/// How the glass is made; shared by all pieces on one screen.
#[derive(Clone)]
pub enum Backdrop {
    /// What is behind the window, blurred live by the compositor.
    Live,
    /// The wallpaper, blurred once. Placed at the origin of the overlay.
    Wallpaper(CompositionBrush),
    Solid,
}

pub struct GlassStyle {
    pub backdrop: Backdrop,
    pub shadow: CompositionNineGridBrush,
    pub shadow_reach: f32,
    pub scale: f32,
    /// Effects are translated for the graphics card when they are made, which costs frames. So all
    /// glass of a kind shares them: what is behind, for a palette, and what lies below in the same window.
    behind: RefCell<Option<(Palette, CompositionBrush)>>,
    below: RefCell<Option<CompositionBrush>>,
}

impl GlassStyle {
    pub fn new(gfx: &Rc<Gfx>, backdrop: Backdrop, scale: f32, strength: f32) -> Result<GlassStyle> {
        let (reach, corner) = ((34.0 * scale).round(), (22.0 * scale).round());
        let inset = reach + corner;
        let n = (inset * 2.0) as u32 + 2;
        let px = shadow_pixels(n, reach, corner, strength);
        let layer = gfx.layer()?;
        layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &px))?;
        layer.stretch()?;
        let nine = gfx.compositor.CreateNineGridBrush()?;
        nine.SetInsets(inset)?;
        nine.SetSource(layer.brush())?;
        Ok(GlassStyle { backdrop, shadow: nine, shadow_reach: reach, scale, behind: Default::default(), below: Default::default() })
    }
    fn behind(&self, c: &Compositor, p: &Palette) -> Result<CompositionBrush> {
        if let Some((_, b)) = self.behind.borrow().as_ref().filter(|b| b.0 == *p) {
            return Ok(b.clone());
        }
        let brush: CompositionBrush = match &self.backdrop {
            Backdrop::Live => {
                let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                // Raw blur washes colours out; put some life back.
                let brush = c.CreateEffectFactory(&Effect::tone(src.cast()?, if p.dark { 1.6 } else { 1.4 }, p.tone.low, p.tone.high))?.CreateBrush()?;
                brush.SetSourceParameter(h!("behind"), &c.CreateHostBackdropBrush()?)?;
                brush.cast()?
            }
            Backdrop::Wallpaper(b) => b.clone(),
            Backdrop::Solid => c.CreateColorBrushWithColor(ui_color(p.solid))?.cast()?,
        };
        self.behind.replace(Some((*p, brush.clone())));
        Ok(brush)
    }
    fn below(&self, c: &Compositor) -> Result<CompositionBrush> {
        if let Some(b) = &*self.below.borrow() {
            return Ok(b.clone());
        }
        let src = CompositionEffectSourceParameter::Create(h!("below"))?;
        let b = c.CreateEffectFactory(&Effect::blur(src.cast::<IGraphicsEffectSource>()?, self.shadow_reach * 0.6))?.CreateBrush()?;
        b.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
        let b: CompositionBrush = b.cast()?;
        self.below.replace(Some(b.clone()));
        Ok(b)
    }
}

/// A line along the edge of the glass. `inset`: how far its middle is from the edge.
pub struct Line {
    pub inset: f32,
    pub width: f32,
    /// From the upper left to the lower right corner instead of straight down.
    pub slanted: bool,
    pub stops: Vec<(f32, Color)>,
}
/// What makes a flat shape look like a thick piece of glass: a dark line outside, light gathered in
/// the rounded edge, and a sharp highlight where the light comes from and where it leaves again.
pub fn edge(p: &Palette) -> [Line; 4] {
    let w = |k: f32| p.rim.alpha(p.rim.a * k);
    let band = |inset, width, k: f32| Line { inset, width, slanted: false, stops: vec![(0.0, w(k)), (0.5, w(k * 0.25)), (1.0, w(k * 0.7))] };
    [
        Line { inset: -0.5, width: 1.0, slanted: false, stops: vec![(0.0, p.edge.alpha(p.edge.a * 0.7)), (1.0, p.edge)] },
        band(3.0, 6.0, 0.07),
        band(1.5, 3.0, 0.12),
        Line { inset: 0.5, width: 1.0, slanted: true, stops: vec![(0.0, w(1.0)), (0.25, w(0.42)), (0.5, w(0.2)), (0.75, w(0.34)), (1.0, w(0.75))] },
    ]
}

fn shadow_pixels(n: u32, reach: f32, corner: f32, strength: f32) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let edge = half - reach;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = ((x as f32 + 0.5 - half).abs(), (y as f32 + 0.5 - half).abs());
            let (qx, qy) = (px - edge + corner, py - edge + corner);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
            // A wide soft fall-off plus a tight contact shadow.
            let soft = (1.0 - (d / reach + 0.12).clamp(0.0, 1.0)).powi(3) * 0.62;
            let tight = (1.0 - (d / (reach * 0.22)).clamp(0.0, 1.0)).powi(2) * 0.30;
            let a = ((soft + tight) * strength).clamp(0.0, 1.0);
            out.extend_from_slice(&[0, 0, 0, (a * 255.0).round() as u8]);
        }
    }
    out
}

/// Where a piece of glass is, in physical pixels of its overlay. `ax`/`ay` say which point of it
/// stays put while it grows: `(0.5, 1.0)` is the middle of the bottom edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    pub radius: f32,
}

/// How much of the glass there is to see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Coat {
    #[default]
    Full,
    /// Without an edge and a shadow, for a bar that goes from one side of the screen to the other.
    Flat,
    /// Only what is in it: it lies on other glass.
    Bare,
    /// No glass at all but black, with a thin line around it. Call `style` after changing to this or from it.
    Ink,
}

pub struct Glass {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    props: CompositionPropertySet,
    backdrop: SpriteVisual,
    tint: SpriteVisual,
    shadow: SpriteVisual,
    rim: ShapeVisual,
    /// Clipped to the shape; its origin is the overlay's origin.
    pub content: ContainerVisual,
    /// Not clipped; its origin is the overlay's origin too.
    pub above: ContainerVisual,
    anchor: Cell<(f32, f32)>,
    values: RefCell<[Animated; 5]>,
    visible: Cell<bool>,
    pressed: Cell<bool>,
    lifted: Cell<f32>,
    swollen: Cell<bool>,
    /// How much of the shadow there is to see.
    shade: Cell<f32>,
    coat: Cell<Coat>,
    fade_until: Cell<Option<Instant>>,
    /// Blurs what other glass of the same window shows underneath.
    frost: RefCell<Option<SpriteVisual>>,
    on_glass: Cell<bool>,
    /// The corners that flow into the edge of the screen, once it hangs from there.
    ears: RefCell<Option<ContainerVisual>>,
    flush: Cell<bool>,
}

/// Room around the glass for the lines outside its edge.
const RIM: f32 = 4.0;
const NAMES: [&HSTRING; 5] = [h!("px"), h!("py"), h!("w"), h!("h"), h!("r")];

impl Glass {
    pub fn new(gfx: &Rc<Gfx>, overlay: (f32, f32)) -> Result<Glass> {
        let c = &gfx.compositor;
        let props = c.CreatePropertySet()?;
        for n in NAMES.iter().chain(&[h!("ax"), h!("ay"), h!("f")]) {
            props.InsertScalar(n, 0.0)?;
        }
        let expr = |e: &HSTRING| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(e)?;
            x.SetReferenceParameter(h!("g"), &props)?;
            Ok(x)
        };
        // What hangs from the edge of the screen reaches beyond it, so that its upper corners are not to be seen.
        let pos2 = expr(h!("Vector2(g.px - g.w * g.ax, g.py - g.h * g.ay - g.f * g.r)"))?;
        let full = expr(h!("Vector2(g.w, g.h + g.f * g.r)"))?;
        let pos3 = expr(&HSTRING::from("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?;
        let size = expr(h!("Vector2(g.w, g.h)"))?;
        let radius = expr(h!("Vector2(Min(g.r, g.h / 2), Min(g.r, g.h / 2))"))?;

        let geo = c.CreateRoundedRectangleGeometry()?;
        geo.StartAnimation(h!("Offset"), &pos2)?;
        geo.StartAnimation(h!("Size"), &full)?;
        geo.StartAnimation(h!("CornerRadius"), &radius)?;

        let root = c.CreateContainerVisual()?;
        let shadow = c.CreateSpriteVisual()?;
        let body = c.CreateContainerVisual()?;
        body.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        let (backdrop, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        for v in [&backdrop, &tint] {
            v.StartAnimation(h!("Offset"), &pos3)?;
            v.StartAnimation(h!("Size"), &size)?;
            body.Children()?.InsertAtTop(v)?;
        }
        let content = c.CreateContainerVisual()?;
        body.Children()?.InsertAtTop(&content)?;
        let above = c.CreateContainerVisual()?;

        // Only as large as the glass: it is a picture of its own while it fades, and one as large as
        // the screen takes longer than a frame.
        let rim = c.CreateShapeVisual()?;
        rim.StartAnimation(h!("Offset"), &expr(&HSTRING::from(format!("Vector3(g.px - g.w * g.ax - {RIM}, g.py - g.h * g.ay - {RIM}, 0)")))?)?;
        rim.StartAnimation(h!("Size"), &expr(&HSTRING::from(format!("Vector2(g.w + {}, g.h + {})", RIM * 2.0, RIM * 2.0)))?)?;

        let kids = root.Children()?;
        kids.InsertAtTop(&shadow)?;
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&rim)?;
        kids.InsertAtTop(&above)?;
        root.SetIsVisible(false)?;
        Ok(Glass {
            gfx: gfx.clone(),
            root,
            props,
            backdrop,
            tint,
            shadow,
            rim,
            content,
            above,
            anchor: Cell::new((0.0, 0.0)),
            values: RefCell::new([Animated::new(0.0); 5]),
            visible: Cell::new(false),
            pressed: Cell::new(false),
            lifted: Cell::new(0.0),
            swollen: Cell::new(false),
            shade: Cell::new(1.0),
            coat: Cell::new(Coat::Full),
            fade_until: Cell::new(None),
            frost: RefCell::new(None),
            on_glass: Cell::new(true),
            ears: RefCell::new(None),
            flush: Cell::new(false),
        })
    }

    pub fn coat(&self, c: Coat) -> Result<()> {
        if self.coat.replace(c) == c {
            return Ok(());
        }
        self.backdrop.SetIsVisible(matches!(c, Coat::Full | Coat::Flat))?;
        self.tint.SetIsVisible(c != Coat::Bare)?;
        self.shadow.SetIsVisible(matches!(c, Coat::Full | Coat::Ink))?;
        self.rim.SetIsVisible(matches!(c, Coat::Full | Coat::Ink))
    }
    /// Hang from the upper edge of the screen, with corners that flow into it. Only for `Coat::Ink`; call `style` after.
    pub fn flush(&self, on: bool) -> Result<()> {
        if self.flush.replace(on) == on {
            return Ok(());
        }
        self.props.InsertScalar(h!("f"), if on { 1.0 } else { 0.0 })?;
        if let Some(e) = self.ears.take() {
            self.root.Children()?.Remove(&e)?;
        }
        if !on {
            return Ok(());
        }
        let c = &self.gfx.compositor;
        let both = c.CreateContainerVisual()?;
        // Each is a ring, of which only the part in the corner is to be seen. They lie one pixel over the rest.
        const THICK: f32 = 80.0;
        for (at, mid) in [("g.px - g.w * g.ax - g.r * 0.55", "0"), ("g.px + g.w * (1 - g.ax) - 1", "g.r * 0.55 + 1")] {
            let ring = c.CreateEllipseGeometry()?;
            ring.StartAnimation(h!("Center"), &self.expr(&HSTRING::from(format!("Vector2({mid}, g.r * 0.55)")))?)?;
            ring.StartAnimation(h!("Radius"), &self.expr(&HSTRING::from(format!("Vector2(g.r * 0.55 + {0}, g.r * 0.55 + {0})", THICK / 2.0)))?)?;
            let shape = c.CreateSpriteShapeWithGeometry(&ring)?;
            shape.SetStrokeThickness(THICK)?;
            shape.SetStrokeBrush(&c.CreateColorBrushWithColor(ui_color(Color::BLACK))?)?;
            let v = c.CreateShapeVisual()?;
            v.Shapes()?.Append(&shape)?;
            v.StartAnimation(h!("Offset"), &self.expr(&HSTRING::from(format!("Vector3({at}, g.py - g.h * g.ay, 0)")))?)?;
            v.StartAnimation(h!("Size"), &self.expr(h!("Vector2(g.r * 0.55 + 1, g.r * 0.55)"))?)?;
            both.Children()?.InsertAtTop(&v)?;
        }
        self.root.Children()?.InsertAbove(&both, &self.shadow)?;
        self.ears.replace(Some(both));
        Ok(())
    }
    /// More or less of the shadow, for something that lies flat while it is small.
    pub fn shade(&self, v: f32, time: Duration) -> Result<()> {
        if self.shade.replace(v) == v {
            return Ok(());
        }
        fade(&self.shadow, None, v, time, Duration::ZERO)
    }
    /// Get a little larger, from the point that stays, as somebody comes near.
    pub fn swell(&self, on: bool, spring: Option<Spring>) -> Result<()> {
        if self.swollen.replace(on) == on {
            return Ok(());
        }
        let (r, (ax, ay)) = (self.target().rect, self.anchor.get());
        self.root.SetCenterPoint(Vector3 { X: r.x + r.w * ax, Y: r.y + r.h * ay, Z: 0.0 })?;
        scale(&self.root, None, if on { 1.06 } else { 1.0 }, spring, Duration::ZERO)
    }
    /// Join it to another one while they are closer than `reach`, like two drops: what is between them gets thinner
    /// the further they are apart, until it breaks.
    pub fn neck(&self, from: &Glass, reach: f32, color: Color) -> Result<()> {
        let c = &self.gfx.compositor;
        let v = c.CreateSpriteVisual()?;
        v.SetBrush(&c.CreateColorBrushWithColor(ui_color(color))?)?;
        const END: &str = "(a.px + a.w * (1 - a.ax))";
        const START: &str = "(b.px - b.w * b.ax)";
        let thin = format!("Clamp(1 - Max({START} - {END}, 0) / {reach}, 0, 1)");
        let both = |e: String| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("a"), &from.props)?;
            x.SetReferenceParameter(h!("b"), &self.props)?;
            Ok(x)
        };
        v.StartAnimation(h!("Size"), &both(format!("Vector2({thin} > 0 ? Max({START} - {END} + b.h * 0.8, 0) : 0, b.h * {thin})"))?)?;
        v.StartAnimation(h!("Offset"), &both(format!("Vector3({END} - b.h * 0.4, b.py - b.h * b.ay + b.h * (1 - {thin}) / 2, 0)"))?)?;
        self.root.Children()?.InsertAtBottom(&v)
    }
    /// For glass that lies on other glass. The live backdrop only knows what is behind the window, so
    /// without this the text underneath would shine through. Call it before `style`.
    pub fn over(&self) -> Result<()> {
        let v = self.gfx.compositor.CreateSpriteVisual()?;
        v.StartAnimation(h!("Offset"), &self.expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
        v.StartAnimation(h!("Size"), &self.expr(h!("Vector2(g.w, g.h)"))?)?;
        self.backdrop.Parent()?.Children()?.InsertAbove(&v, &self.backdrop)?;
        self.frost.replace(Some(v));
        Ok(())
    }
    /// Whether there is other glass underneath right now. That blur costs as much as all the rest.
    pub fn on_glass(&self, on: bool, s: &GlassStyle) -> Result<()> {
        if self.on_glass.replace(on) != on {
            if let Some(f) = &*self.frost.borrow() {
                f.SetIsVisible(on && matches!(s.backdrop, Backdrop::Live))?;
            }
        }
        Ok(())
    }
    /// One of the lines light draws along the edge.
    fn line(&self, l: &Line, scale: f32) -> Result<CompositionSpriteShape> {
        let c = &self.gfx.compositor;
        // Hairlines stay hairlines on a sharper screen, only the soft bands grow.
        let (w, i) = if l.width > 1.0 { (l.width * scale, l.inset * scale) } else { (l.width, l.inset) };
        let geo = c.CreateRoundedRectangleGeometry()?;
        geo.StartAnimation(h!("Offset"), &self.expr(&HSTRING::from(format!("Vector2({0}, {0} - g.f * g.r)", RIM + i)))?)?;
        geo.StartAnimation(h!("Size"), &self.expr(&HSTRING::from(format!("Vector2(Max(g.w - 2 * ({i}), 0), Max(g.h + g.f * g.r - 2 * ({i}), 0))")))?)?;
        geo.StartAnimation(h!("CornerRadius"), &self.expr(&HSTRING::from(format!("Vector2(Max(Min(g.r, g.h / 2) - ({i}), 0), Max(Min(g.r, g.h / 2) - ({i}), 0))")))?)?;
        let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
        shape.SetStrokeThickness(w)?;
        let brush = c.CreateLinearGradientBrush()?;
        brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        brush.SetEndPoint(Vector2 { X: if l.slanted { 1.0 } else { 0.0 }, Y: 1.0 })?;
        for (at, col) in &l.stops {
            brush.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(*at, ui_color(*col))?)?;
        }
        shape.SetStrokeBrush(&brush)?;
        Ok(shape)
    }
    /// A formula in which `g` is the shape.
    fn expr(&self, e: &HSTRING) -> Result<ExpressionAnimation> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(e)?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        Ok(x)
    }

    pub fn style(&self, s: &GlassStyle, p: &Palette) -> Result<()> {
        let c = &self.gfx.compositor;
        self.backdrop.SetBrush(&s.behind(c, p)?)?;
        if let Some(f) = &*self.frost.borrow() {
            let live = matches!(s.backdrop, Backdrop::Live);
            if live {
                f.SetBrush(&s.below(c)?)?;
            }
            f.SetIsVisible(live && self.on_glass.get())?;
        }
        // The wallpaper is drawn as if the sprite were the whole screen.
        let expr = |e: &HSTRING| self.expr(e);
        if let Backdrop::Wallpaper(_) = s.backdrop {
            self.backdrop.StopAnimation(h!("Offset"))?;
            self.backdrop.StopAnimation(h!("Size"))?;
            self.backdrop.SetOffset(Vector3::default())?;
            self.backdrop.SetSize(self.content.Parent()?.cast::<Visual>()?.Size()?)?;
        } else {
            self.backdrop.StartAnimation(h!("Offset"), &expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
            self.backdrop.StartAnimation(h!("Size"), &expr(h!("Vector2(g.w, g.h)"))?)?;
        }
        let tint = c.CreateLinearGradientBrush()?;
        tint.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        tint.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(p.tint.0))?)?;
        tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(p.tint.1))?)?;
        let ink = self.coat.get() == Coat::Ink;
        if ink {
            self.tint.SetBrush(&c.CreateColorBrushWithColor(ui_color(Color::BLACK))?)?;
        } else {
            self.tint.SetBrush(&tint)?;
        }

        let lines = self.rim.Shapes()?;
        lines.Clear()?;
        // The soft bands are light in moving glass; on a still picture the two hairlines are enough.
        let still = !matches!(s.backdrop, Backdrop::Live);
        let thin = Line { inset: 0.5, width: 1.0, slanted: false, stops: vec![(0.0, Color::WHITE.alpha(0.07)), (1.0, Color::WHITE.alpha(0.17))] };
        let all = if ink && self.flush.get() {
            vec![]
        } else if ink {
            vec![thin]
        } else {
            edge(p).into_iter().filter(|l| !still || l.width <= 1.0).collect()
        };
        for l in all {
            lines.Append(&self.line(&l, s.scale)?)?;
        }

        self.shadow.SetBrush(&s.shadow)?;
        let r = s.shadow_reach;
        self.shadow.StartAnimation(h!("Offset"), &expr(&HSTRING::from(format!("Vector3(g.px - g.w * g.ax - {r}, g.py - g.h * g.ay - g.f * g.r - {r} + {}, 0)", (r * 0.18).round())))?)?;
        self.shadow.StartAnimation(h!("Size"), &expr(&HSTRING::from(format!("Vector2(g.w + {}, g.h + g.f * g.r + {})", r * 2.0, r * 2.0)))?)
    }

    pub fn resize_overlay(&self, w: f32, h: f32) -> Result<()> {
        let s = Vector2 { X: w, Y: h };
        self.content.Parent()?.cast::<Visual>()?.SetSize(s)
    }

    /// Tie content of size `w`×`h` to the resting point: while the glass grows from its bottom
    /// edge the content stays on that edge and is only uncovered.
    pub fn pin(&self, v: &ContainerVisual, w: f32, h: f32) -> Result<()> {
        v.SetSize(Vector2 { X: w, Y: h })?;
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(g.px - {w} * g.ax, g.py - {h} * g.ay, 0)")))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("Offset"), &x)
    }

    fn numbers(&self, s: Shape) -> [f32; 5] {
        let (ax, ay) = self.anchor.get();
        [s.rect.x + s.rect.w * ax, s.rect.y + s.rect.h * ay, s.rect.w, s.rect.h, s.radius]
    }

    /// Change the resting point without moving anything.
    pub fn set_anchor(&self, ax: f32, ay: f32) -> Result<()> {
        if self.anchor.get() == (ax, ay) {
            return Ok(());
        }
        let now = Instant::now();
        let shape = self.shape(now);
        self.anchor.set((ax, ay));
        self.props.InsertScalar(h!("ax"), ax)?;
        self.props.InsertScalar(h!("ay"), ay)?;
        self.move_to(shape, None)
    }

    /// Head for a shape. `None` jumps there.
    pub fn move_to(&self, s: Shape, spring: Option<Spring>) -> Result<()> {
        let now = Instant::now();
        let target = self.numbers(s);
        let mut vals = self.values.borrow_mut();
        for (i, a) in vals.iter_mut().enumerate() {
            if a.target() == target[i] && (spring.is_some() || a.settled(now)) {
                continue;
            }
            drive(&self.gfx.compositor, &self.props, NAMES[i], a, target[i], spring, now)?;
        }
        Ok(())
    }
    /// Where it is on screen right now.
    pub fn shape(&self, now: Instant) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].value(now));
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn target(&self) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].target());
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn settled(&self, now: Instant) -> bool {
        self.values.borrow().iter().all(|v| v.settled(now))
    }
    pub fn visible(&self) -> bool {
        self.visible.get()
    }
    pub fn show(&self) -> Result<()> {
        self.visible.set(true);
        self.fade_until.set(None);
        self.root.SetIsVisible(true)?;
        self.fade_parts(None, 1.0, Duration::ZERO, Duration::ZERO)?;
        scale(&self.root, None, 1.0, None, Duration::ZERO)
    }
    /// Each part fades by itself. Faded together they would first be drawn into a picture of their own, in which
    /// there is nothing behind the glass to blur: it would turn from clear to frosted when the fade ends.
    fn fade_parts(&self, from: Option<f32>, to: f32, time: Duration, after: Duration) -> Result<()> {
        for v in [&self.backdrop, &self.tint].into_iter().chain(&*self.frost.borrow()) {
            fade(v, from, to, time, after)?;
        }
        fade(&self.shadow, from, to * self.shade.get(), time, after)?;
        fade(&self.rim, from, to, time, after)?;
        if let Some(e) = &*self.ears.borrow() {
            fade(e, from, to, time, after)?;
        }
        fade(&self.content, from, to, time, after)?;
        fade(&self.above, from, to, time, after)
    }
    pub fn hide(&self) -> Result<()> {
        self.visible.set(false);
        self.fade_until.set(None);
        self.root.SetIsVisible(false)
    }
    /// Give way a little under the finger.
    pub fn press(&self, down: bool, on: Option<Spring>) -> Result<()> {
        if self.pressed.replace(down) == down {
            return Ok(());
        }
        let r = self.target().rect;
        // What hangs from the edge does not come off it.
        let y = if self.flush.get() { r.y } else { r.cy() };
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: y, Z: 0.0 })?;
        scale(&self.root, None, if down { 0.955 } else { 1.0 }, on, Duration::ZERO)
    }
    /// Rise towards the pointer by `dy` pixels; 0 to lie down again.
    pub fn lift(&self, dy: f32, on: Option<Spring>) -> Result<()> {
        if self.lifted.replace(dy) == dy {
            return Ok(());
        }
        go(&self.root, h!("Offset.Y"), None, dy, on, Duration::ZERO)
    }
    /// The point that stays while the glass grows, for expressions about it.
    pub(crate) fn rest(&self, v: &Visual) -> Result<()> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(h!("Vector3(g.px, g.py, 0)"))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("CenterPoint"), &x)
    }
    pub fn anchor(&self) -> (f32, f32) {
        self.anchor.get()
    }
    /// Fade and scale in from the point nearest its owner.
    /// `small` is how much of its size it starts with; 1 only fades.
    pub fn pop_in(&self, from: (f32, f32), small: f32, time: Duration) -> Result<()> {
        self.show()?;
        if time.is_zero() {
            return Ok(());
        }
        self.root.SetCenterPoint(Vector3 { X: from.0, Y: from.1, Z: 0.0 })?;
        // It can be read before it has come to rest.
        self.fade_parts(Some(0.0), 1.0, time.mul_f32(0.65), Duration::ZERO)?;
        let quick = 0.14 / time.as_secs_f32();
        scale(&self.root, Some(small), 1.0, (small < 1.0).then_some(Spring::new(26.0 * quick, 0.88)), Duration::ZERO)
    }
    /// Appear from the side: `dx` further to the right, and from there to its place.
    pub fn come_in(&self, dx: f32, time: Duration) -> Result<()> {
        self.show()?;
        if time.is_zero() {
            return Ok(());
        }
        self.fade_parts(Some(0.0), 1.0, time.mul_f32(0.6), Duration::ZERO)?;
        let x = self.root.Offset()?.X;
        go(&self.root, h!("Offset.X"), Some(x + dx), x, Some(Spring::new(26.0 * 0.14 / time.as_secs_f32().max(0.05), 0.95)), Duration::ZERO)
    }
    pub fn pop_out(&self, time: Duration) -> Result<()> {
        self.pop_out_after(time, Duration::ZERO)
    }
    /// The same, a moment later.
    pub fn pop_out_after(&self, time: Duration, after: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + after + time));
        // It only fades. Shrinking on the way out draws the eye to what is over.
        self.fade_parts(None, 0.0, time, after)
    }
    /// On its way out, but still to be seen.
    pub fn leaving(&self) -> bool {
        self.fade_until.get().is_some()
    }
    /// Finish a `pop_out`. Returns when to call again.
    pub fn tick(&self, now: Instant) -> Result<Option<Instant>> {
        match self.fade_until.get() {
            Some(t) if now >= t => self.hide().map(|_| None),
            other => Ok(other),
        }
    }
}

/// Run one number on a spring in the compositor, starting from where it is and how fast it moves.
pub fn drive(c: &Compositor, props: &CompositionPropertySet, name: &HSTRING, a: &mut Animated, target: f32, spring: Option<Spring>, now: Instant) -> Result<()> {
    let from = a.value(now);
    let v = a.go(now, target, spring);
    match spring {
        Some(s) if !a.settled(now) => {
            let x = c.CreateSpringScalarAnimation()?;
            x.SetDampingRatio(s.zeta)?;
            x.SetPeriod(span(s.period()))?;
            x.SetInitialValue(&single(from)?)?;
            x.SetInitialVelocity(v)?;
            x.SetFinalValue(&single(target)?)?;
            props.StartAnimation(name, &x)
        }
        _ => {
            props.InsertScalar(name, target)?;
            put(props, name, target)
        }
    }
}

pub fn fade(v: &impl Interface, from: Option<f32>, to: f32, time: Duration, delay: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    if time.is_zero() {
        v.SetOpacity(to)?;
        return put(&v, h!("Opacity"), to);
    }
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    // Evenly, with soft ends: with the curve of movements half of a short fade would be over in one frame.
    let soft = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.3, Y: 0.1 }, Vector2 { X: 0.4, Y: 1.0 })?;
    a.InsertKeyFrameWithEasingFunction(1.0, to, &soft)?;
    a.SetDuration(span(time))?;
    if !delay.is_zero() {
        a.SetDelayTime(span(delay))?;
        if from.is_some() {
            a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        }
    }
    v.StartAnimation(h!("Opacity"), &a)
}

/// Both sides of a visual's size, each animated on its own: other movements touch only one of them.
const SIDES: [&HSTRING; 2] = [h!("Scale.X"), h!("Scale.Y")];

pub fn zoom(v: &impl Interface, from: Option<f32>, to: f32, time: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    SIDES.iter().try_for_each(|n| v.StartAnimation(n, &a))
}

/// Set one number of something that may be moving, at once. An animation surely takes the place of
/// the one before. A value set after stopping that one can get lost, because the compositor skips
/// what it believes to be there already and does not know where the animation has got to.
pub fn put(o: &impl Interface, name: &HSTRING, v: f32) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let a = o.Compositor()?.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, v)?;
    a.InsertKeyFrame(1.0, v)?;
    a.SetDuration(span(Duration::from_millis(1)))?;
    o.StartAnimation(name, &a)
}

/// Send one number of something to a value: on a spring that starts from where it is, as fast as it
/// moves, or from `from`; without a spring at once. It sets out `after` a while.
pub fn go(o: &impl Interface, name: &HSTRING, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    // A spring without a way to go would not even start, and leave everything as it is.
    let Some(s) = on.filter(|_| from != Some(to)) else {
        return put(&o, name, to);
    };
    let a = c.CreateSpringScalarAnimation()?;
    a.SetDampingRatio(s.zeta)?;
    a.SetPeriod(span(s.period()))?;
    a.SetFinalValue(&single(to)?)?;
    if let Some(f) = from {
        a.SetInitialValue(&single(f)?)?;
    }
    if !after.is_zero() {
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    o.StartAnimation(name, &a)
}
pub fn scale(v: &impl Interface, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    SIDES.iter().try_for_each(|n| go(v, n, from, to, on, after))
}

/// Quick start, long soft landing.
pub fn ease(c: &Compositor) -> Result<CubicBezierEasingFunction> {
    c.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.3, Y: 1.0 })
}
