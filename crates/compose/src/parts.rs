//! Small things that move on top of painted content. The compositor runs all of them; once
//! started they cost the program nothing. Sizes are physical pixels.
use crate::effect::Effect;
use crate::gfx::{Gfx, Layer};
use crate::glass::{ease, fade, go, put, span, ui_color};
use crate::painter::TextStyle;
use rancor_motion::Spring;
use rancor_shapes::color::Color;
use rancor_shapes::{rect, Rect};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

/// Move a visual to a place, on a spring or at once.
pub fn glide(v: &impl Interface, x: f32, y: f32, on: Option<Spring>) -> Result<()> {
    let v: Visual = v.cast()?;
    match on {
        Some(s) => {
            go(&v, h!("Offset.X"), None, x, Some(s), Duration::ZERO)?;
            go(&v, h!("Offset.Y"), None, y, Some(s), Duration::ZERO)
        }
        None => {
            v.SetOffset(v3(x, y))?;
            put(&v, h!("Offset.X"), x)?;
            put(&v, h!("Offset.Y"), y)
        }
    }
}

/// A rounded outline or highlight that glides from place to place.
pub struct Frame {
    pub visual: ShapeVisual,
    geo: CompositionRoundedRectangleGeometry,
    shape: CompositionSpriteShape,
    line: f32,
    at: Cell<Option<Rect>>,
}

impl Frame {
    /// `line`: thickness of the outline; 0 for a filled highlight.
    pub fn new(gfx: &Gfx, area: (f32, f32), line: f32, col: Color) -> Result<Frame> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(area.0, area.1))?;
        visual.SetOpacity(0.0)?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
        if line > 0.0 {
            shape.SetStrokeThickness(line)?;
        }
        visual.Shapes()?.Append(&shape)?;
        let f = Frame { visual, geo, shape, line, at: Cell::new(None) };
        f.color(gfx, col)?;
        Ok(f)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        if self.line > 0.0 {
            self.shape.SetStrokeBrush(&b)
        } else {
            self.shape.SetFillBrush(&b)
        }
    }
    pub fn at(&self) -> Option<Rect> {
        self.at.get()
    }
    /// Glides when it is already showing, otherwise appears in place.
    pub fn go(&self, r: Rect, radius: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let was = self.at.replace(Some(r));
        if was == Some(r) {
            return Ok(());
        }
        let i = self.line / 2.0;
        let a = r.inset(i, i);
        let q = (radius - i).max(0.0).min(a.w / 2.0).min(a.h / 2.0);
        self.geo.SetCornerRadius(v2(q, q))?;
        match on.filter(|_| was.is_some()) {
            Some(k) => self.shape_to(a, k)?,
            None => {
                self.geo.SetOffset(v2(a.x, a.y))?;
                self.geo.SetSize(v2(a.w, a.h))?;
                Self::parts(a).into_iter().try_for_each(|(n, v)| put(&self.geo, n, v))?;
            }
        }
        if was.is_none() {
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
    fn shape_to(&self, a: Rect, on: Spring) -> Result<()> {
        Self::parts(a).into_iter().try_for_each(|(n, v)| go(&self.geo, n, None, v, Some(on), Duration::ZERO))
    }
    fn parts(a: Rect) -> [(&'static HSTRING, f32); 4] {
        [(h!("Offset.X"), a.x), (h!("Offset.Y"), a.y), (h!("Size.X"), a.w), (h!("Size.Y"), a.h)]
    }
    /// Draw in by `by` under a finger, and out again with 0.
    pub fn squeeze(&self, by: f32, on: Option<Spring>) -> Result<()> {
        let i = self.line / 2.0 + by;
        match (self.at.get(), on) {
            (Some(r), Some(s)) => self.shape_to(r.inset(i, i), s),
            _ => Ok(()),
        }
    }
    /// Off and on again, if it can be seen. Returns how long that takes.
    pub fn blink(&self) -> Result<Duration> {
        if self.at.get().is_none() {
            return Ok(Duration::ZERO);
        }
        let c = self.visual.Compositor()?;
        let (a, hold, time) = (c.CreateScalarKeyFrameAnimation()?, c.CreateStepEasingFunction()?, Duration::from_millis(110));
        [(0.0, 0.0), (0.5, 0.0), (0.51, 1.0), (1.0, 1.0)].iter().try_for_each(|(t, o)| a.InsertKeyFrameWithEasingFunction(*t, *o, &hold))?;
        a.SetDuration(span(time))?;
        self.visual.StartAnimation(h!("Opacity"), &a)?;
        Ok(time)
    }
    pub fn hide(&self, time: Duration) -> Result<()> {
        if self.at.take().is_some() {
            fade(&self.visual, None, 0.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
}

/// A round box: where, how round, in which colour.
pub type RoundBox = (Rect, f32, Color);
type BoxPart = (CompositionRoundedRectangleGeometry, CompositionColorBrush, Cell<RoundBox>);

/// Round boxes that belong together, such as a switch and its knob. Each glides to its new place and
/// colour by itself, so a control moves without being painted again.
pub struct Boxes {
    pub visual: ShapeVisual,
    parts: Vec<BoxPart>,
}
impl Boxes {
    /// Where, how round and in which colour, from the lowest to the highest.
    pub fn new(gfx: &Gfx, area: (f32, f32), boxes: &[RoundBox]) -> Result<Boxes> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(area.0, area.1))?;
        let mut parts = vec![];
        for b in boxes {
            let geo = c.CreateRoundedRectangleGeometry()?;
            geo.SetOffset(v2(b.0.x, b.0.y))?;
            geo.SetSize(v2(b.0.w, b.0.h))?;
            geo.SetCornerRadius(v2(b.1, b.1))?;
            let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
            let brush = c.CreateColorBrushWithColor(ui_color(b.2))?;
            shape.SetFillBrush(&brush)?;
            visual.Shapes()?.Append(&shape)?;
            parts.push((geo, brush, Cell::new(*b)));
        }
        Ok(Boxes { visual, parts })
    }
    pub fn len(&self) -> usize {
        self.parts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
    pub fn go(&self, boxes: &[RoundBox], on: Option<Spring>, time: Duration) -> Result<()> {
        for ((geo, brush, at), to) in self.parts.iter().zip(boxes) {
            let was = at.replace(*to);
            if was.0 != to.0 {
                Frame::parts(to.0).into_iter().try_for_each(|(n, v)| go(geo, n, None, v, on, Duration::ZERO))?;
            }
            if was.1 != to.1 {
                geo.SetCornerRadius(v2(to.1, to.1))?;
            }
            if was.2 != to.2 {
                let c = brush.Compositor()?;
                let a = c.CreateColorKeyFrameAnimation()?;
                a.InsertKeyFrameWithEasingFunction(1.0, ui_color(to.2), &ease(&c)?)?;
                a.SetDuration(span(time.max(Duration::from_millis(1))))?;
                brush.StartAnimation(h!("Color"), &a)?;
            }
        }
        Ok(())
    }
}

/// Something that lies on scrolled content fades at the edges of the view like the content does.
/// `y` and `h` say where it is, `view` and `total` are the heights of the view and of the content.
pub fn soft_edge_of(v: &Visual, scroller: &Visual, y: f32, h: f32, view: f32, total: f32, soft: f32) -> Result<()> {
    let m = y + h / 2.0;
    let e = format!("Clamp(({m}+s.Offset.Y)/Max(Clamp(-s.Offset.Y,0,{soft}),1),0,1)*Clamp(({}-s.Offset.Y)/Max(Clamp({}+s.Offset.Y,0,{soft}),1),0,1)", view - m, total - view);
    let a = v.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
    a.SetReferenceParameter(h!("s"), scroller)?;
    v.StartAnimation(h!("Opacity"), &a)
}

/// Bars that dance to the music.
pub struct Wave {
    pub visual: ShapeVisual,
    props: CompositionPropertySet,
    shapes: Vec<CompositionSpriteShape>,
    /// How many heights can be told apart, and which ones are showing.
    steps: f32,
    shown: Cell<[i32; 5]>,
}
const BAR: [&HSTRING; 5] = [h!("a"), h!("b"), h!("c"), h!("d"), h!("e")];

impl Wave {
    pub fn new(gfx: &Gfx, r: Rect, col: Color) -> Result<Wave> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        let props = c.CreatePropertySet()?;
        let step = r.w / BAR.len() as f32;
        let w = (step * 0.62).round().max(2.0);
        let mut shapes = vec![];
        for (i, n) in BAR.iter().enumerate() {
            props.InsertScalar(n, 0.0)?;
            let geo = c.CreateRoundedRectangleGeometry()?;
            geo.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
            let x = (i as f32 * step + (step - w) / 2.0).round();
            let tall = format!("({w} + ({} - {w}) * p.{n})", r.h);
            for (name, e) in [(h!("Size"), format!("Vector2({w}, {tall})")), (h!("Offset"), format!("Vector2({x}, ({} - {tall}) / 2)", r.h))] {
                let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
                e.SetReferenceParameter(h!("p"), &props)?;
                geo.StartAnimation(name, &e)?;
            }
            let s = c.CreateSpriteShapeWithGeometry(&geo)?;
            visual.Shapes()?.Append(&s)?;
            shapes.push(s);
        }
        let w = Wave { visual, props, shapes, steps: (r.h - w).max(1.0), shown: Cell::new([0; 5]) };
        w.color(gfx, col)?;
        Ok(w)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        self.shapes.iter().try_for_each(|s| s.SetFillBrush(&b))
    }
    /// Loudness of each bar, 0–1; it is reached in `time`. In steps without a `time`: the compositor then draws one frame for each,
    /// and none at all as long as nobody could see a difference.
    pub fn set(&self, levels: &[f32; 5], time: Duration) -> Result<()> {
        let shown = levels.map(|v| (v.clamp(0.0, 1.0) * self.steps).round() as i32);
        if self.shown.replace(shown) == shown {
            return Ok(());
        }
        if time.is_zero() {
            return BAR.iter().zip(shown).try_for_each(|(n, v)| put(&self.props, n, v as f32 / self.steps));
        }
        let c = self.props.Compositor()?;
        for (n, v) in BAR.iter().zip(levels) {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, v.clamp(0.0, 1.0), &c.CreateLinearEasingFunction()?)?;
            a.SetDuration(span(time))?;
            self.props.StartAnimation(n, &a)?;
        }
        Ok(())
    }
}

/// A line of text too long for its place, passing by with soft edges.
pub struct Marquee {
    pub visual: SpriteVisual,
    text: Layer,
    _mask: Layer,
    /// How far it goes until it looks the same again.
    way: f32,
    time: Duration,
    until: Cell<Option<Instant>>,
}
impl Marquee {
    pub fn new(gfx: &Rc<Gfx>, r: Rect, scale: f32, text: &str, style: TextStyle) -> Result<Marquee> {
        let c = &gfx.compositor;
        // The edge on the left lies before the text, so its first letter is whole at rest.
        const SOFT: f32 = 8.0;
        let r = rect(r.x - SOFT * scale, r.y, r.w + SOFT * scale, r.h);
        let one = gfx.shared.measure(text, style.size, style.weight, None).0.ceil() + 36.0;
        let (w, h) = (r.w / scale, r.h / scale);
        let line = gfx.layer()?;
        line.paint(one + w, h, scale, |p| {
            p.text(text, rect(SOFT, 0.0, one, h), style);
            p.text(text, rect(SOFT + one, 0.0, one, h), style);
        })?;
        let mask = gfx.layer()?;
        mask.paint(w, h, scale, |p| {
            let white = Color::WHITE;
            p.fill_gradient(p.area(), 0.0, &[(0.0, white.alpha(0.0)), (SOFT / w, white), (0.9, white), (1.0, white.alpha(0.0))], true)
        })?;
        let b = c.CreateMaskBrush()?;
        b.SetSource(line.brush())?;
        b.SetMask(mask.brush())?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetBrush(&b)?;
        let m = Marquee { visual, text: line, _mask: mask, way: (one * scale).round(), time: Duration::from_secs_f32(one / 32.0), until: Cell::new(None) };
        m.pass(Duration::from_millis(1800))?;
        Ok(m)
    }
    /// Pass by once and rest. If it went on for ever, the compositor would have to draw every frame of the screen for it.
    pub fn pass(&self, after: Duration) -> Result<()> {
        let now = Instant::now();
        if self.until.get().is_some_and(|t| t > now) {
            return Ok(());
        }
        self.until.set(Some(now + after + self.time));
        let c = self.visual.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, 0.0)?;
        a.InsertKeyFrameWithEasingFunction(1.0, -self.way, &c.CreateLinearEasingFunction()?)?;
        a.SetDuration(span(self.time))?;
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        self.text.brush().StartAnimation(h!("Offset.X"), &a)
    }
}

/// Let a strip of scrolled content fade out at the edges of its view instead of being cut off.
/// `scroller` moves the strips, `y` is the strip's place on it, `view` and `total` are heights.
pub fn soft_edges(gfx: &Gfx, strip: &Layer, scroller: &Visual, y: f32, view: f32, total: f32, soft: f32) -> Result<()> {
    let c = &gfx.compositor;
    let g = c.CreateLinearGradientBrush()?;
    g.SetMappingMode(CompositionMappingMode::Absolute)?;
    g.SetStartPoint(v2(0.0, 0.0))?;
    g.SetEndPoint(v2(0.0, view))?;
    let expr = |e: String| -> Result<ExpressionAnimation> {
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        e.SetReferenceParameter(h!("s"), scroller)?;
        Ok(e)
    };
    // Nothing fades at an end that has been reached.
    let top = format!("Clamp(-s.Offset.Y, 0, {soft}) / {view}");
    let bottom = format!("1 - Clamp({total} - {view} + s.Offset.Y, 0, {soft}) / {view}");
    for (a, at) in [(0.0, None), (1.0, Some(top)), (1.0, Some(bottom)), (0.0, None)] {
        let last = g.ColorStops()?.Size()? == 3;
        let s = c.CreateColorGradientStopWithOffsetAndColor(last as u8 as f32, ui_color(Color::WHITE.alpha(a)))?;
        if let Some(e) = at {
            s.StartAnimation(h!("Offset"), &expr(e)?)?;
        }
        g.ColorStops()?.Append(&s)?;
    }
    g.StartAnimation(h!("Offset"), &expr(format!("Vector2(0, -s.Offset.Y - {y})"))?)?;
    let b = c.CreateMaskBrush()?;
    b.SetSource(strip.brush())?;
    b.SetMask(&g)?;
    strip.visual.SetBrush(&b)
}

/// A bar of frosted glass over scrolled content: what passes underneath shows through, blurred.
pub struct Frost {
    pub visual: ContainerVisual,
    blur: SpriteVisual,
    tint: SpriteVisual,
}
impl Frost {
    /// `clear`: whether there is blur at all; otherwise the tint alone has to do.
    pub fn new(gfx: &Gfx, sigma: f32, tint: Color, clear: bool) -> Result<Frost> {
        let c = &gfx.compositor;
        let f = Frost { visual: c.CreateContainerVisual()?, blur: c.CreateSpriteVisual()?, tint: c.CreateSpriteVisual()? };
        if clear {
            let src = CompositionEffectSourceParameter::Create(h!("below"))?;
            let brush = c.CreateEffectFactory(&Effect::blur(src.cast::<IGraphicsEffectSource>()?, sigma))?.CreateBrush()?;
            brush.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
            f.blur.SetBrush(&brush)?;
        }
        f.tint.SetBrush(&c.CreateColorBrushWithColor(ui_color(if clear { tint } else { tint.alpha(1.0) }))?)?;
        f.visual.Children()?.InsertAtTop(&f.blur)?;
        f.visual.Children()?.InsertAtTop(&f.tint)?;
        Ok(f)
    }
    pub fn place(&self, r: Rect) -> Result<()> {
        self.visual.SetOffset(v3(r.x, r.y))?;
        self.visual.SetClip(&self.visual.Compositor()?.CreateInsetClip()?)?;
        [&self.blur, &self.tint].iter().try_for_each(|v| v.SetSize(v2(r.w, r.h)))?;
        self.visual.SetSize(v2(r.w, r.h))
    }
}

/// What is behind the window, blurred by the system, under a colour of our own.
pub fn behind(gfx: &Gfx, tint: Color, clear: bool) -> Result<ContainerVisual> {
    let c = &gfx.compositor;
    let v = c.CreateContainerVisual()?;
    v.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
    let full = || -> Result<SpriteVisual> {
        let s = c.CreateSpriteVisual()?;
        s.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        v.Children()?.InsertAtTop(&s)?;
        Ok(s)
    };
    if clear {
        let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
        let brush = c.CreateEffectFactory(&Effect::tone(src.cast::<IGraphicsEffectSource>()?, 1.5, 0.0, 1.0))?.CreateBrush()?;
        brush.SetSourceParameter(h!("behind"), &c.CreateHostBackdropBrush()?)?;
        full()?.SetBrush(&brush)?;
    }
    full()?.SetBrush(&c.CreateColorBrushWithColor(ui_color(if clear { tint } else { tint.alpha(1.0) }))?)?;
    Ok(v)
}

/// The blinking line in a text field.
pub struct Caret {
    pub visual: SpriteVisual,
}
impl Caret {
    pub fn new(gfx: &Gfx, col: Color) -> Result<Caret> {
        let visual = gfx.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&gfx.compositor.CreateColorBrushWithColor(ui_color(col))?)?;
        Ok(Caret { visual })
    }
    /// Every move starts the blink over, so it is always visible while typing.
    pub fn place(&self, r: Rect) -> Result<()> {
        self.visual.SetOffset(v3(r.x.round(), r.y.round()))?;
        self.visual.SetSize(v2(r.w.max(1.0).round(), r.h.round()))?;
        let c = self.visual.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let step = c.CreateStepEasingFunctionWithStepCount(1)?;
        a.InsertKeyFrame(0.0, 1.0)?;
        a.InsertKeyFrameWithEasingFunction(0.5, 0.0, &step)?;
        a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &step)?;
        a.SetDuration(span(Duration::from_millis(1060)))?;
        // It stays lit when nobody has typed for a while, and then the screen can rest too.
        a.SetIterationCount(8)?;
        self.visual.StartAnimation(h!("Opacity"), &a)
    }
}

/// The edge of the screen a dock stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    Bottom,
    Left,
    Right,
}

fn slow_down(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}
/// How far the pointer reaches: icons near it grow. One per bar.
pub struct Lens {
    pub props: CompositionPropertySet,
    /// Where the pointer is, how strong it was and is going to be, since when, and how long that takes.
    x: Cell<f32>,
    run: Cell<(f32, f32, Instant, Duration)>,
}
impl Lens {
    pub fn new(gfx: &Gfx) -> Result<Lens> {
        let props = gfx.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("x"), 0.0)?;
        props.InsertScalar(h!("k"), 0.0)?;
        Ok(Lens { props, x: Cell::new(0.0), run: Cell::new((0.0, 0.0, Instant::now(), Duration::ZERO)) })
    }
    /// Let a visual centred at `x` (in the lens' coordinates) grow up to `max` times.
    pub fn attach(&self, v: &Visual, reach: f32, max: f32) -> Result<()> {
        let c = v.Compositor()?;
        let near = "Max(0, 1 - Abs(this.Target.Offset.X + this.Target.Size.X / 2 - l.x) / r)";
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1)")))?;
        e.SetReferenceParameter(h!("l"), &self.props)?;
        e.SetScalarParameter(h!("r"), reach)?;
        e.SetScalarParameter(h!("m"), max - 1.0)?;
        v.StartAnimation(h!("Scale"), &e)
    }
    /// Like `attach`, but the neighbours make room for each other: all of them together get wider by `reach * (max - 1)`.
    /// It grows from the ground, `room` before its edge. The formula for the way to the side is the integral of the one
    /// for the size.
    pub fn attach_dock(&self, v: &Visual, stands: Stand, room: f32, reach: f32, max: f32) -> Result<()> {
        let mid = if stands == Stand::Bottom { "v.Offset.X + v.Size.X / 2" } else { "v.Offset.Y + v.Size.Y / 2" };
        self.near(v, mid, reach)?;
        self.bind(&v.Properties()?, v, h!("size"), "1 + l.k * m * p.near * p.near * (3 - 2 * p.near)", reach, max)?;
        let way = Self::way(mid);
        let by = match stands {
            Stand::Bottom => format!("v.Size.X / 2 * (1 - p.size) + {way}, (v.Size.Y - {room}) * (1 - p.size)"),
            Stand::Left => format!("{room} * (1 - p.size), v.Size.Y / 2 * (1 - p.size) + {way}"),
            Stand::Right => format!("(v.Size.X - {room}) * (1 - p.size), v.Size.Y / 2 * (1 - p.size) + {way}"),
        };
        let e = format!("Matrix4x4.CreateScale(Vector3(p.size, p.size, 1)) * Matrix4x4.CreateTranslation(Vector3({by}, 0))");
        self.bind(v, v, h!("TransformMatrix"), &e, reach, max)
    }
    /// What only moves aside with them; its middle is at `x` of the way along the dock.
    pub fn attach_beside(&self, v: &Visual, stands: Stand, x: f32, reach: f32, max: f32) -> Result<()> {
        self.near(v, &format!("{x}"), reach)?;
        let way = Self::way(&format!("{x}"));
        self.bind(v, v, h!("TransformMatrix"), &format!("Matrix4x4.CreateTranslation(Vector3({}))", if stands == Stand::Bottom { format!("{way}, 0, 0") } else { format!("0, {way}, 0") }), reach, max)
    }
    /// How near the pointer is, from 0 to 1. A formula may not be long, so it is kept with the visual.
    fn near(&self, v: &Visual, mid: &str, reach: f32) -> Result<()> {
        let p = v.Properties()?;
        p.InsertScalar(h!("near"), 0.0)?;
        p.InsertScalar(h!("size"), 1.0)?;
        self.bind(&p, v, h!("near"), &format!("Max(0, 1 - Abs({mid} - l.x) / r)"), reach, 1.0)
    }
    fn way(mid: &str) -> String {
        format!("({mid} < l.x ? -1 : 1) * l.k * m * r * (0.5 - p.near * p.near * p.near * (1 - p.near / 2))")
    }
    fn bind(&self, on: &impl Interface, v: &Visual, what: &HSTRING, e: &str, reach: f32, max: f32) -> Result<()> {
        let e = v.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        e.SetReferenceParameter(h!("l"), &self.props)?;
        e.SetReferenceParameter(h!("p"), &v.Properties()?)?;
        e.SetReferenceParameter(h!("v"), v)?;
        e.SetScalarParameter(h!("r"), reach)?;
        e.SetScalarParameter(h!("m"), max - 1.0)?;
        on.cast::<CompositionObject>()?.StartAnimation(what, &e)
    }
    pub fn follow(&self, x: f32) -> Result<()> {
        self.x.set(x);
        self.props.InsertScalar(h!("x"), x)
    }
    /// 1 while the pointer is over the bar, 0 otherwise.
    pub fn strength(&self, k: f32, time: Duration) -> Result<()> {
        let was = self.now(Instant::now()).1;
        let c = self.props.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let time = time.max(Duration::from_millis(1));
        // Straight pieces, so that `now` can say exactly what the compositor shows.
        const N: usize = 8;
        let straight = c.CreateLinearEasingFunction()?;
        a.InsertKeyFrame(0.0, was)?;
        for i in 1..=N {
            let t = i as f32 / N as f32;
            a.InsertKeyFrameWithEasingFunction(t, was + (k - was) * slow_down(t), &straight)?;
        }
        a.SetDuration(span(time))?;
        self.run.set((was, k, Instant::now(), time));
        self.props.StartAnimation(h!("k"), &a)
    }
    /// Where the pointer is, how strong the lens is just now, and whether that is still changing.
    pub fn now(&self, at: Instant) -> (f32, f32, bool) {
        let (from, to, since, time) = self.run.get();
        let t = if time.is_zero() { 1.0 } else { (at.saturating_duration_since(since).as_secs_f32() / time.as_secs_f32()).min(1.0) };
        (self.x.get(), from + (to - from) * slow_down(t), t < 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::*;

    #[test]
    fn the_compositor_understands_the_lens() {
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        let lens = Lens::new(&gfx).unwrap();
        let v = || gfx.compositor.CreateContainerVisual().unwrap().cast::<Visual>().unwrap();
        lens.attach(&v(), 92.0, 1.4).unwrap();
        for s in [Stand::Bottom, Stand::Left, Stand::Right] {
            lens.attach_beside(&v(), s, 40.5, 120.0, 1.55).unwrap();
            lens.attach_dock(&v(), s, 8.75, 120.0, 1.55).unwrap();
        }
    }
}
