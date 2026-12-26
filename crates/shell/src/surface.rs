//! A piece of glass together with what is in it. Painting happens only here; everything that
//! moves is handed to the compositor.
use crate::state::{Field, State, What};
use crate::ui::{draw_sprite, Ctx, Drawn, Mover, Out, Spot, Sprite, Ui};
use crate::views;
use rancor_compose::glass::{fade, go, scale, zoom};
use rancor_compose::parts::{glide, soft_edge_of, soft_edges, Boxes, Caret, Frame, Lens, Marquee, Wave};
use rancor_compose::play;
use rancor_compose::{Coat, Gfx, Glass, GlassStyle, Layer, Shape};
use rancor_core::color::{Color, Palette};
use rancor_core::config::{Edge, Island, Spread};
use rancor_core::{rect, Rect};
use rancor_motion::{Motion, Slack, Spring};
use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What painting needs to know.
pub struct Cx<'a> {
    pub gfx: &'a Rc<Gfx>,
    pub st: &'a State,
    pub motion: Motion,
    pub ctx: Ctx,
    pub scale: f32,
    pub lens: &'a Lens,
}

const TILE: f32 = 480.0;

pub fn px(r: Rect, k: f32) -> Rect {
    let (x, y) = ((r.x * k).round(), (r.y * k).round());
    rect(x, y, (r.right() * k).round() - x, (r.bottom() * k).round() - y)
}

/// One of the clickable places of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Chrome(usize),
    Body(usize),
}

/// The controls whose parts glide.
#[derive(Default)]
struct Movers(HashMap<String, Moving>);
struct Moving {
    is: Mover,
    holder: ContainerVisual,
    boxes: Boxes,
    label: Option<Layer>,
    /// The words before, on their way out or gone from sight.
    past: Option<Layer>,
    /// It fades at the edges of what is scrolled.
    soft: bool,
}
/// Something scrolled: what moves it, the height of the view and of everything.
type Scrolled<'a> = (&'a ContainerVisual, f32, f32);

impl Movers {
    /// Room around a control for the shadow of its knob.
    const ROOM: f32 = 4.0;
    fn sync(&mut self, cx: &Cx, host: &ContainerVisual, list: &[Mover], near: (f32, f32), scrolled: Option<Scrolled>) -> Result<()> {
        if list.is_empty() && self.0.is_empty() {
            return Ok(());
        }
        let k = cx.scale;
        let kids = host.Children()?;
        let mut old = std::mem::take(&mut self.0);
        for m in list.iter().filter(|m| m.r.bottom() > near.0 && m.r.y < near.1) {
            let r = px(m.r.inset(-Self::ROOM, -Self::ROOM), k);
            let local = |a: Rect| px(a, k).offset(-r.x, -r.y);
            let boxes: Vec<_> = m.boxes.iter().map(|b| (local(b.0), b.1 * k, b.2)).collect();
            let was = old.remove(&m.key).filter(|o| o.boxes.len() == boxes.len() && (o.is.r.w, o.is.r.h) == (m.r.w, m.r.h));
            let fresh = was.is_none();
            let mut o = match was {
                Some(o) => o,
                None => {
                    let holder = cx.gfx.compositor.CreateContainerVisual()?;
                    let b = Boxes::new(cx.gfx, (r.w, r.h), &boxes)?;
                    holder.Children()?.InsertAtTop(&b.visual)?;
                    kids.InsertAtTop(&holder)?;
                    Moving { is: m.clone(), holder, boxes: b, label: None, past: None, soft: false }
                }
            };
            // When the whole control moved, its parts go along at once.
            let moved = o.is.r != m.r;
            if fresh || moved {
                o.holder.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
            }
            let on = cx.motion.follow().filter(|_| !m.held && !fresh);
            o.boxes.go(&boxes, on, cx.motion.content_in())?;
            if let Some((a, s, t)) = &m.label {
                let a = local(*a);
                let other = o.is.label.as_ref().is_some_and(|w| w.1 != *s);
                let roll = (m.rolls && other && !cx.motion.reduced).then_some((a.h * 0.7).round());
                if let Some(by) = roll {
                    if let Some(p) = o.past.take() {
                        o.holder.Children()?.Remove(&p.visual)?;
                    }
                    if let Some(l) = o.label.take() {
                        fade(&l.visual, None, 0.0, cx.motion.content_in(), Duration::ZERO)?;
                        glide(&l.visual, a.x, a.y - by, cx.motion.retreat())?;
                        o.past = Some(l);
                    }
                }
                let new = o.label.is_none();
                if new {
                    o.label = Some(cx.gfx.layer()?);
                    o.holder.Children()?.InsertAtTop(&o.label.as_ref().unwrap().visual)?;
                }
                let l = o.label.as_ref().unwrap();
                if new || l.stale() || o.is.label.as_ref().is_none_or(|w| (&w.1, w.2, w.0.w) != (s, *t, a.w / k)) {
                    l.paint(a.w / k, a.h / k, k, |p| p.text(s, p.area(), *t))?;
                }
                glide(&l.visual, a.x, a.y, None)?;
                // The words do not travel; they light up where the box is going.
                if other {
                    fade(&l.visual, Some(0.0), 1.0, if roll.is_some() { cx.motion.content_in() * 2 } else { cx.motion.content_in() }, Duration::ZERO)?;
                }
                if let Some(by) = roll {
                    go(&l.visual, h!("Offset.Y"), Some(a.y + by), a.y, cx.motion.retreat(), Duration::ZERO)?;
                }
            }
            match scrolled {
                Some((s, view, total)) if total > view => {
                    if !o.soft || moved {
                        soft_edge_of(&o.holder.cast()?, &s.cast()?, r.y, r.h, view * k, total * k, 26.0 * k)?;
                        o.soft = true;
                    }
                }
                _ if o.soft => {
                    fade(&o.holder, None, 1.0, Duration::ZERO, Duration::ZERO)?;
                    o.soft = false;
                }
                _ => {}
            }
            o.is = m.clone();
            self.0.insert(m.key.clone(), o);
        }
        for o in old.into_values() {
            kids.Remove(&o.holder)?;
        }
        Ok(())
    }
    /// Take them along to another host, so that they go on from where they are.
    fn take(&mut self, from: &ContainerVisual, to: &ContainerVisual) -> Result<Movers> {
        for o in self.0.values_mut() {
            from.Children()?.Remove(&o.holder)?;
            to.Children()?.InsertAtTop(&o.holder)?;
            if std::mem::take(&mut o.soft) {
                fade(&o.holder, None, 1.0, Duration::ZERO, Duration::ZERO)?;
            }
        }
        Ok(Movers(std::mem::take(&mut self.0)))
    }
}

/// The scrolled part. It is painted in strips, and only the ones near the view exist.
struct Body {
    what: What,
    movers: Movers,
    clip: ContainerVisual,
    scroller: ContainerVisual,
    strips: BTreeMap<i32, Layer>,
    hover: Frame,
    ring: Option<Frame>,
    focus: Option<Frame>,
    caret: Option<Caret>,
    thumb: SpriteVisual,
    area: Rect,
    total: f32,
    scroll: f32,
    tail: Option<String>,
    slack: Slack,
    out: Out,
}

impl Body {
    fn new(cx: &Cx, host: &ContainerVisual, what: &What, area: Rect, total: f32) -> Result<Body> {
        let c = &cx.gfx.compositor;
        let k = cx.scale;
        let a = px(area, k);
        let clip = c.CreateContainerVisual()?;
        clip.SetOffset(Vector3 { X: a.x, Y: a.y, Z: 0.0 })?;
        clip.SetSize(Vector2 { X: a.w, Y: a.h })?;
        clip.SetClip(&c.CreateInsetClip()?)?;
        let scroller = c.CreateContainerVisual()?;
        clip.Children()?.InsertAtTop(&scroller)?;
        let hover = Frame::new(cx.gfx, (a.w, total * k), 0.0, cx.st.pal_of(what).glow)?;
        scroller.Children()?.InsertAtTop(&hover.visual)?;
        let thumb = c.CreateSpriteVisual()?;
        thumb.SetBrush(&c.CreateColorBrushWithColor(rancor_compose::glass::ui_color(cx.st.pal_of(what).faint))?)?;
        thumb.SetOpacity(0.0)?;
        clip.Children()?.InsertAtTop(&thumb)?;
        host.Children()?.InsertAtTop(&clip)?;
        Ok(Body {
            what: what.clone(),
            movers: Movers::default(),
            clip,
            scroller,
            strips: BTreeMap::new(),
            hover,
            ring: None,
            focus: None,
            caret: None,
            thumb,
            area,
            total,
            scroll: 0.0,
            tail: None,
            slack: Slack::default(),
            out: Out::default(),
        })
    }
    fn paint(&mut self, cx: &Cx, w: &What, again: bool) -> Result<()> {
        let k = cx.scale;
        let last = ((self.total / TILE).ceil() as i32 - 1).max(0);
        let from = (((self.scroll - TILE * 0.5) / TILE).floor() as i32).clamp(0, last);
        let to = (((self.scroll + self.area.h + TILE * 0.5) / TILE).floor() as i32).clamp(0, last);
        let kids = self.scroller.Children()?;
        self.strips.retain(|i, l| {
            let keep = (from - !again as i32..=to + !again as i32).contains(i);
            if !keep {
                let _ = kids.Remove(&l.visual);
            }
            keep
        });
        for i in from..=to {
            if self.strips.contains_key(&i) && !again {
                continue;
            }
            let y = i as f32 * TILE;
            let h = TILE.min(self.total - y).max(1.0);
            let fresh = !self.strips.contains_key(&i);
            if fresh {
                self.strips.insert(i, cx.gfx.layer()?);
            }
            let l = &self.strips[&i];
            let out = &mut self.out;
            l.paint(self.area.w, h, k, |p| {
                p.inner(rect(0.0, -y, self.area.w, self.total), |p| {
                    let mut ui = Ui::of(p, cx.st, cx.ctx, w);
                    views::body(&mut ui, w);
                    *out = ui.out;
                })
            })?;
            if fresh {
                let top = (y * k).round();
                l.visual.SetOffset(Vector3 { X: 0.0, Y: top, Z: 0.0 })?;
                if self.limit() > 0.0 {
                    soft_edges(cx.gfx, l, &self.scroller.cast()?, top, self.area.h * k, self.total * k, 26.0 * k)?;
                }
                kids.InsertAtBottom(&l.visual)?;
            }
        }
        let near = (from as f32 * TILE, (to + 1) as f32 * TILE);
        self.movers.sync(cx, &self.scroller, &self.out.movers, near, Some((&self.scroller, self.area.h, self.total)))?;
        match self.out.ring {
            Some((r, q)) => {
                if self.ring.is_none() {
                    let f = Frame::new(cx.gfx, (self.area.w * k, self.total * k), (2.0 * k).round(), cx.st.pal.accent)?;
                    kids.InsertAtTop(&f.visual)?;
                    self.ring = Some(f);
                }
                self.ring.as_ref().unwrap().go(px(r, k), q * k, cx.motion.follow(), Duration::ZERO)?;
            }
            None => {
                if let Some(f) = self.ring.take() {
                    kids.Remove(&f.visual)?;
                }
            }
        }
        match (self.out.caret, &self.caret) {
            (Some(r), Some(c)) => c.place(px(r, k))?,
            (Some(r), None) => {
                let c = Caret::new(cx.gfx, cx.st.pal.accent)?;
                kids.InsertAtTop(&c.visual)?;
                c.place(px(r, k))?;
                self.caret = Some(c);
            }
            (None, _) => {
                if let Some(c) = self.caret.take() {
                    kids.Remove(&c.visual)?;
                }
            }
        }
        Ok(())
    }
    /// Scroll no further than it takes to see all of `r`.
    fn show(&mut self, cx: &Cx, w: &What, r: Rect) -> Result<()> {
        let spring = cx.motion.follow().map(|s| Spring::new(s.omega, 1.0));
        // Clear of the edges, where everything fades. At the top the heading above it comes along.
        const EDGE: f32 = 24.0;
        if r.y < 60.0 {
            self.go(cx, w, 0.0, spring)
        } else if r.y - EDGE < self.scroll {
            self.go(cx, w, r.y - EDGE, spring)
        } else if r.bottom() + EDGE > self.scroll + self.area.h {
            self.go(cx, w, r.bottom() + EDGE - self.area.h, spring)
        } else {
            Ok(())
        }
    }
    fn limit(&self) -> f32 {
        (self.total - self.area.h).max(0.0)
    }
    /// Put the mark on the right edge where the scrolling has got to.
    fn mark(&self, k: f32, spring: Option<Spring>) -> Result<()> {
        let h = (self.area.h * self.area.h / self.total.max(1.0)).max(24.0);
        let y = (self.area.h - h) * self.scroll / self.limit().max(1.0);
        self.thumb.SetSize(Vector2 { X: (3.0 * k).round(), Y: h * k })?;
        glide(&self.thumb, ((self.area.w - 4.0) * k).round(), y * k, spring)
    }
    fn go(&mut self, cx: &Cx, w: &What, to: f32, spring: Option<Spring>) -> Result<()> {
        let to = to.clamp(0.0, self.limit());
        if to == self.scroll {
            return Ok(());
        }
        self.scroll = to;
        self.paint(cx, w, false)?;
        glide(&self.scroller, 0.0, -(to * cx.scale).round(), spring)?;
        // Show for a moment where we are.
        self.mark(cx.scale, spring)?;
        let a = cx.gfx.compositor.CreateScalarKeyFrameAnimation()?;
        for (t, v) in [(0.1, 1.0), (0.6, 1.0), (1.0, 0.0)] {
            a.InsertKeyFrame(t, v)?;
        }
        a.SetDuration(rancor_compose::glass::span(Duration::from_millis(900)))?;
        self.thumb.StartAnimation(h!("Opacity"), &a)
    }
}

/// A sprite on screen. A picture has two parts: the outer one glides to its place and grows under
/// the pointer, the picture inside gives way and hops.
struct Live {
    sprite: Sprite,
    pic: Option<(ContainerVisual, Layer)>,
    dot: Option<Frame>,
    shade: OnceCell<SpriteVisual>,
}

/// The point of a picture that stays where it is while it grows: it stands on the edge of the screen, the mark turns
/// around its middle.
fn ground(cx: &Cx, d: &Drawn, r: Rect) -> (f32, f32) {
    let room = if matches!(d, Drawn::Dock { .. }) { views::mac::ROOM * cx.scale } else { 0.0 };
    match (d, cx.st.edge(Island::Apps)) {
        (Drawn::Mark, _) => (r.w / 2.0, r.h / 2.0),
        (Drawn::Fan { middle, .. }, _) => (middle.0 * cx.scale, middle.1 * cx.scale),
        (_, Edge::Bottom) => (r.w / 2.0, r.h - room),
        (_, Edge::Top) => (r.w / 2.0, room),
        (_, Edge::Left) => (room, r.h / 2.0),
        (_, Edge::Right) => (r.w - room, r.h / 2.0),
    }
}

/// What can happen to a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Poke {
    Down,
    Up,
    /// So many units high.
    Hop(f32),
}
/// How far a hop goes when something opens, or calls for attention.
pub const LEAP: f32 = 15.0;

/// One content of the glass. When the content becomes something else, a new page fades in.
pub struct Page {
    root: ContainerVisual,
    above: ContainerVisual,
    chrome: Layer,
    pal: Palette,
    size: Rect,
    body: Option<Body>,
    movers: Movers,
    hover: Option<Frame>,
    choice: Option<Frame>,
    ring: Option<Frame>,
    focus: Option<Frame>,
    caret: Option<Caret>,
    wave: Option<(Rect, Color, Wave)>,
    marquee: Option<(Rect, String, Marquee)>,
    mirror: Option<(Rect, SpriteVisual)>,
    sprites: HashMap<String, Live>,
    /// On their way out: from where to take them, and when.
    gone: Vec<(ContainerVisual, Visual, Instant)>,
    turned: bool,
    /// The highlight is where the pointer is, without gliding there.
    quick: bool,
    /// Follows the pointer, so it is not told where to be.
    pub held: Option<String>,
    pub out: Out,
}

impl Page {
    fn new(cx: &Cx, glass: &Glass) -> Result<Page> {
        let c = &cx.gfx.compositor;
        let (root, above) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let chrome = cx.gfx.layer()?;
        root.Children()?.InsertAtTop(&chrome.visual)?;
        glass.content.Children()?.InsertAtTop(&root)?;
        glass.above.Children()?.InsertAtTop(&above)?;
        Ok(Page {
            root,
            above,
            chrome,
            pal: cx.st.pal,
            size: Rect::default(),
            body: None,
            movers: Movers::default(),
            hover: None,
            choice: None,
            ring: None,
            focus: None,
            caret: None,
            wave: None,
            marquee: None,
            mirror: None,
            sprites: HashMap::new(),
            gone: vec![],
            turned: false,
            quick: false,
            held: None,
            out: Out::default(),
        })
    }

    fn drop_part(&self, v: &impl Interface) {
        if let Ok(v) = v.cast::<Visual>() {
            let _ = self.root.Children().and_then(|c| c.Remove(&v));
        }
    }

    /// `at`: the glass' target in units of the interface.
    fn paint(&mut self, cx: &Cx, glass: &Glass, w: &What, at: Rect) -> Result<()> {
        let k = cx.scale;
        self.pal = cx.st.pal_of(w);
        let p = px(at, k);
        if (p.w, p.h) != (self.size.w, self.size.h) {
            self.size = p;
            glass.pin(&self.root, p.w, p.h)?;
            glass.pin(&self.above, p.w, p.h)?;
            // These are as large as the page.
            for f in [self.hover.take(), self.choice.take(), self.ring.take(), self.focus.take()].into_iter().flatten() {
                self.drop_part(&f.visual);
            }
        }
        let mut out = Out::default();
        self.chrome.paint(at.w, at.h, k, |p| {
            let mut ui = Ui::of(p, cx.st, cx.ctx, w);
            views::draw(&mut ui, w);
            out = ui.out;
        })?;
        self.out = out;
        self.quick = matches!(w, What::Menu(_));
        self.movers.sync(cx, &self.root, &self.out.movers, (0.0, at.h), None)?;
        self.parts(cx)?;
        self.sprites(cx)?;
        match self.out.body {
            Some((area, total)) => {
                if self.body.as_ref().is_none_or(|b| b.area != area || b.total != total || b.what != *w || b.tail != self.out.tail) {
                    let was = self.body.take();
                    let mut b = Body::new(cx, &self.root, w, area, total)?;
                    b.tail = self.out.tail.clone();
                    // It is read from its end, and stays there while it grows.
                    if b.tail.is_some() && was.as_ref().is_none_or(|o| o.tail != b.tail || o.scroll >= o.limit() - 2.0) {
                        b.scroll = b.limit();
                        glide(&b.scroller, 0.0, -(b.scroll * k).round(), None)?;
                    }
                    match was {
                        Some(mut old) if old.what == *w => {
                            if b.scroll == 0.0 {
                                b.scroll = old.scroll.clamp(0.0, b.limit());
                            }
                            glide(&b.scroller, 0.0, -(b.scroll * k).round(), None)?;
                            b.movers = old.movers.take(&old.scroller, &b.scroller)?;
                            self.drop_part(&old.clip);
                        }
                        // Another page of the same thing: this one leaves the way the next one comes in.
                        Some(old) => {
                            let (out, into) = (cx.motion.content_out(), cx.motion.content_in());
                            if into.is_zero() {
                                self.drop_part(&old.clip);
                            } else {
                                let way = views::way(&old.what, w) * k;
                                let y = px(area, k).y;
                                fade(&old.clip, None, 0.0, out, Duration::ZERO)?;
                                self.gone.push((self.root.clone(), old.clip.cast()?, Instant::now() + out));
                                fade(&b.clip, Some(0.0), 1.0, into, out.mul_f32(0.4))?;
                                go(&b.clip, h!("Offset.Y"), Some(y + way), y, cx.motion.retreat(), Duration::ZERO)?;
                            }
                        }
                        None => {}
                    }
                    // It must be in its place before it is seen for the first time.
                    b.mark(k, None)?;
                    self.body = Some(b);
                }
                self.body.as_mut().unwrap().paint(cx, w, true)?;
            }
            None => {
                if let Some(b) = self.body.take() {
                    self.drop_part(&b.clip);
                }
            }
        }
        Ok(())
    }

    fn parts(&mut self, cx: &Cx) -> Result<()> {
        let (k, pal, kids) = (cx.scale, &self.pal, self.root.Children()?);
        let area = (self.size.w, self.size.h);
        match self.out.choice {
            Some((r, q)) => {
                if self.choice.is_none() {
                    let f = Frame::new(cx.gfx, area, 0.0, pal.raised)?;
                    // Under the text.
                    kids.InsertAtBottom(&f.visual)?;
                    self.choice = Some(f);
                }
                self.choice.as_ref().unwrap().go(px(r, k), q * k, cx.motion.follow(), Duration::ZERO)?;
            }
            None => {
                if let Some(f) = self.choice.take() {
                    self.drop_part(&f.visual);
                }
            }
        }
        match self.out.ring {
            Some((r, q)) => {
                if self.ring.is_none() {
                    let f = Frame::new(cx.gfx, area, (2.0 * k).round(), pal.accent)?;
                    kids.InsertAtTop(&f.visual)?;
                    self.ring = Some(f);
                }
                self.ring.as_ref().unwrap().go(px(r, k), q * k, cx.motion.follow(), Duration::ZERO)?;
            }
            None => {
                if let Some(f) = self.ring.take() {
                    self.drop_part(&f.visual);
                }
            }
        }
        match self.out.wave {
            Some((r, c)) => {
                let r = px(r, k);
                match &mut self.wave {
                    Some((at, col, w)) if *at == r => {
                        if *col != c {
                            *col = c;
                            w.color(cx.gfx, c)?;
                        }
                    }
                    _ => {
                        if let Some(w) = self.wave.take() {
                            self.drop_part(&w.2.visual);
                        }
                        let w = Wave::new(cx.gfx, r, c)?;
                        kids.InsertAtTop(&w.visual)?;
                        self.wave = Some((r, c, w));
                    }
                }
            }
            None => {
                if let Some(w) = self.wave.take() {
                    self.drop_part(&w.2.visual);
                }
            }
        }
        let camera = if let crate::state::Mirror::On(c) = &cx.st.mirror { Some(c) } else { None };
        match self.out.mirror.zip(camera) {
            Some(((r, q), cam)) => {
                let r = px(r, k);
                if self.mirror.as_ref().is_none_or(|m| m.0 != r) {
                    if let Some(m) = self.mirror.take() {
                        self.drop_part(&m.1);
                    }
                    let c = &cx.gfx.compositor;
                    cam.player.SetSurfaceSize(windows::Foundation::Size { Width: r.w, Height: r.h })?;
                    let b = c.CreateSurfaceBrushWithSurface(&cam.player.GetSurface(c)?.CompositionSurface()?)?;
                    b.SetStretch(CompositionStretch::UniformToFill)?;
                    let v = c.CreateSpriteVisual()?;
                    v.SetBrush(&b)?;
                    v.SetSize(Vector2 { X: r.w, Y: r.h })?;
                    v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
                    let round = c.CreateRoundedRectangleGeometry()?;
                    round.SetSize(Vector2 { X: r.w, Y: r.h })?;
                    round.SetCornerRadius(Vector2 { X: q * k, Y: q * k })?;
                    v.SetClip(&c.CreateGeometricClipWithGeometry(&round)?)?;
                    // Left is left, as in a mirror.
                    v.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: 0.0, Z: 0.0 })?;
                    v.SetScale(Vector3 { X: -1.0, Y: 1.0, Z: 1.0 })?;
                    fade(&v, Some(0.0), 1.0, cx.motion.content_in() * 2, Duration::ZERO)?;
                    kids.InsertAtTop(&v)?;
                    self.mirror = Some((r, v));
                }
            }
            None => {
                if let Some(m) = self.mirror.take() {
                    self.drop_part(&m.1);
                }
            }
        }
        match self.out.marquee.clone() {
            Some((r, t, s)) => {
                let r = px(r, k);
                if self.marquee.as_ref().is_none_or(|m| m.0 != r || m.1 != t) {
                    if let Some(m) = self.marquee.take() {
                        self.drop_part(&m.2.visual);
                    }
                    let m = Marquee::new(cx.gfx, r, k, &t, s)?;
                    kids.InsertAtTop(&m.visual)?;
                    self.marquee = Some((r, t, m));
                }
            }
            None => {
                if let Some(m) = self.marquee.take() {
                    self.drop_part(&m.2.visual);
                }
            }
        }
        match self.out.caret {
            Some(r) => {
                if self.caret.is_none() {
                    let c = Caret::new(cx.gfx, pal.accent)?;
                    kids.InsertAtTop(&c.visual)?;
                    self.caret = Some(c);
                }
                self.caret.as_ref().unwrap().place(px(r, k))?;
            }
            None => {
                if let Some(c) = self.caret.take() {
                    self.drop_part(&c.visual);
                }
            }
        }
        Ok(())
    }

    /// Match the sprites on screen with the ones the view declared: move, change, add, remove.
    fn sprites(&mut self, cx: &Cx) -> Result<()> {
        let k = cx.scale;
        let kids = self.above.Children()?;
        let list = std::mem::take(&mut self.out.sprites);
        let first = self.sprites.is_empty();
        let mut old = std::mem::take(&mut self.sprites);
        for s in &list {
            let r = px(s.r, k);
            let was = old.remove(&s.key);
            let fresh = was.is_none();
            let mut live = was.unwrap_or(Live { sprite: s.clone(), pic: None, dot: None, shade: OnceCell::new() });
            let q = r.h / 2.0;
            match &s.draw {
                Drawn::Dot(col) => {
                    if live.dot.is_none() {
                        let most = self.size.w.max(self.size.h) * 4.0;
                        let f = Frame::new(cx.gfx, (most, most), 0.0, *col)?;
                        kids.InsertAtBottom(&f.visual)?;
                        live.dot = Some(f);
                    }
                    let d = live.dot.as_ref().unwrap();
                    if live.sprite.draw != s.draw {
                        d.color(cx.gfx, *col)?;
                    }
                    if cx.st.mac() && (fresh || live.sprite.r != s.r) && cx.st.cfg.bar.magnify && !cx.motion.reduced {
                        let dock = crate::layout::dock(cx.st, cx.ctx);
                        cx.lens.attach_beside(&d.visual.cast()?, dock.stand(), dock.along(r.cx(), r.cy()), dock.reach() * k, dock.growth)?;
                    }
                    d.go(r, q, cx.motion.follow(), cx.motion.content_in())?;
                }
                _ => {
                    let changed = live.sprite.draw != s.draw || live.sprite.r.w != s.r.w;
                    if live.pic.is_none() {
                        let (holder, l) = (cx.gfx.compositor.CreateContainerVisual()?, cx.gfx.layer()?);
                        holder.Children()?.InsertAtTop(&l.visual)?;
                        kids.InsertAtTop(&holder)?;
                        live.pic = Some((holder, l));
                    }
                    let (holder, l) = live.pic.as_ref().unwrap();
                    if fresh || changed || l.stale() {
                        // Twice the pixels where the picture may grow.
                        let more = if s.magnify { 2.0 } else { 1.0 };
                        l.paint(s.r.w, s.r.h, k * more, |p| {
                            let a = p.area();
                            draw_sprite(p, &cx.st.pal, &s.draw, a)
                        })?;
                        l.stretch()?;
                        l.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
                        holder.SetSize(Vector2 { X: r.w, Y: r.h })?;
                    }
                    let sized = fresh || (live.sprite.r.w, live.sprite.r.h) != (s.r.w, s.r.h);
                    if sized {
                        let (x, y) = ground(cx, &s.draw, r);
                        l.visual.SetCenterPoint(Vector3 { X: x, Y: y, Z: 0.0 })?;
                    }
                    if sized && s.magnify {
                        let (x, y) = ground(cx, &s.draw, r);
                        holder.SetCenterPoint(Vector3 { X: x, Y: y, Z: 0.0 })?;
                        if cx.st.cfg.bar.magnify && !cx.motion.reduced && cx.st.mac() {
                            let dock = crate::layout::dock(cx.st, cx.ctx);
                            cx.lens.attach_dock(&holder.cast()?, dock.stand(), views::mac::ROOM * k, dock.reach() * k, dock.growth)?;
                        } else if cx.st.cfg.bar.magnify && !cx.motion.reduced {
                            cx.lens.attach(&holder.cast()?, 92.0 * k, 1.0 + (cx.st.cfg.bar.growth - 1.0) * 0.75)?;
                        }
                    }
                    if self.held.as_deref() != Some(&s.key) {
                        glide(holder, r.x, r.y, cx.motion.follow().filter(|_| !fresh))?;
                    }
                    if fresh && !first {
                        fade(holder, Some(0.0), 1.0, cx.motion.content_in(), Duration::ZERO)?;
                        scale(&l.visual, Some(0.6), 1.0, cx.motion.retreat(), Duration::ZERO)?;
                    }
                }
            }
            live.sprite = s.clone();
            self.sprites.insert(s.key.clone(), live);
        }
        let out = cx.motion.popover();
        for (_, l) in old {
            let v: Visual = match (&l.pic, &l.dot) {
                (Some((holder, l)), _) => {
                    zoom(&l.visual, None, 0.6, out)?;
                    holder.cast()?
                }
                (_, Some(d)) => d.visual.cast()?,
                _ => continue,
            };
            fade(&v, None, 0.0, out, Duration::ZERO)?;
            self.gone.push((self.above.clone(), v, Instant::now() + out));
        }
        self.out.sprites = list;
        Ok(())
    }
    /// Put a held sprite under the pointer.
    pub fn carry(&self, key: &str, x: f32, y: Option<f32>, k: f32) -> Result<()> {
        if let Some((l, s)) = self.sprites.get(key).and_then(|l| Some((l.pic.as_ref()?, &l.sprite))) {
            glide(&l.0, ((x - s.r.w / 2.0) * k).round(), (y.map_or(s.r.y, |y| y - s.r.h / 2.0) * k).round(), None)?;
        }
        Ok(())
    }
    /// What comes out of a folder flies out of `root`, or back into it.
    pub fn unfold(&self, cx: &Cx, root: (f32, f32), out: bool) -> Result<()> {
        let k = cx.scale;
        for l in self.sprites.values() {
            let Some((holder, p)) = &l.pic else { continue };
            let r = l.sprite.r;
            let (x, y) = ground(cx, &l.sprite.draw, px(r, k));
            let by = ((root.0 - r.x) * k - x, (root.1 - r.y) * k - y);
            let on = if out { cx.motion.panel() } else { cx.motion.retreat() };
            let way = |d: f32| if out { (on.map(|_| d), 0.0) } else { (None, d) };
            for (name, (from, to)) in [(h!("Offset.X"), way(by.0)), (h!("Offset.Y"), way(by.1))] {
                go(&p.visual, name, from, to, on, Duration::ZERO)?;
            }
            let (from, to) = way(1.0);
            scale(&p.visual, from.map(|_| 0.45), if to == 0.0 { 1.0 } else { 0.45 }, on, Duration::ZERO)?;
            // It stands straight in the folder, and leans as it comes out.
            if let Drawn::Fan { lean, .. } = l.sprite.draw {
                let (from, to) = way(-lean.to_degrees());
                go(&p.visual, h!("RotationAngleInDegrees"), from, to, on, Duration::ZERO)?;
            }
            if out {
                fade(holder, Some(0.0), 1.0, cx.motion.content_in(), Duration::ZERO)?;
            }
        }
        Ok(())
    }

    /// Let a picture feel what happened to it.
    pub fn poke(&self, cx: &Cx, key: &str, p: Poke) -> Result<()> {
        let Some((live, (_, l))) = self.sprites.get(key).and_then(|l| Some((l, l.pic.as_ref()?))) else { return Ok(()) };
        let edge = cx.st.edge(Island::Apps);
        // Away from the edge it stands on.
        let up = if matches!(edge, Edge::Bottom | Edge::Right) { cx.scale } else { -cx.scale };
        match p {
            // It only gets darker: what is pressed in the middle of others should not move.
            Poke::Down => {
                if live.shade.get().is_none() {
                    let _ = live.shade.set(play::shade(l)?);
                }
                fade(live.shade.get().unwrap(), None, 0.42, Duration::from_millis(40), Duration::ZERO)
            }
            Poke::Up => live.shade.get().map_or(Ok(()), |s| fade(s, None, 0.0, Duration::from_millis(180), Duration::ZERO)),
            Poke::Hop(_) if cx.motion.reduced => Ok(()),
            Poke::Hop(high) => play::hop(&l.visual.cast()?, edge.upright(), high * up, cx.motion.hop()),
        }
    }
    /// The pictures come out one after another, starting at the pointer. `x` is where that is on the page.
    pub fn emerge(&self, cx: &Cx, x: f32, after: Duration) -> Result<()> {
        let down = if cx.st.edge(Island::Apps) == Edge::Bottom { 18.0 } else { -18.0 } * cx.scale;
        for l in self.sprites.values().filter(|l| l.sprite.magnify) {
            let Some((_, p)) = &l.pic else { continue };
            let far = (l.sprite.r.cx() - x).abs();
            let after = after + cx.motion.wave(far * 2.2);
            let on = cx.motion.emerge((1.0 - far / 400.0).max(0.0));
            go(&p.visual, h!("Offset.Y"), on.map(|_| down), 0.0, on, after)?;
            scale(&p.visual, on.map(|_| 0.7), 1.0, on, after)?;
        }
        Ok(())
    }
    /// The mark lies on its side while Start is open.
    pub fn turn(&mut self, cx: &Cx, on: bool) -> Result<()> {
        if std::mem::replace(&mut self.turned, on) == on {
            return Ok(());
        }
        match self.sprites.values().find(|l| l.sprite.draw == Drawn::Mark).and_then(|l| l.pic.as_ref()) {
            Some((_, l)) => go(&l.visual, h!("RotationAngleInDegrees"), None, if on { 90.0 } else { 0.0 }, cx.motion.panel(), Duration::ZERO),
            None => Ok(()),
        }
    }

    /// A place gives way under the finger and lights up from there; `None` when it is let go.
    pub fn press(&mut self, cx: &Cx, p: Place, at: Option<(f32, f32)>) -> Result<()> {
        let k = cx.scale;
        let frame = match p {
            Place::Chrome(_) => self.hover.as_ref(),
            Place::Body(_) => self.body.as_ref().map(|b| &b.hover),
        };
        if let Some(f) = frame {
            let (by, on) = if at.is_some() { (2.0 * k, cx.motion.feedback()) } else { (0.0, cx.motion.bounce()) };
            f.squeeze(by, on)?;
        }
        let time = cx.motion.bloom();
        let Some(((x, y), (r, q))) = at.zip(self.spot(p).and_then(|s| Some((s.r, s.glow?)))).filter(|_| !time.is_zero()) else { return Ok(()) };
        let c = self.pal.glow;
        let light = c.alpha((c.a * 3.2).min(0.5));
        // Above what is painted, below what moves.
        let (host, above, x, y): (_, Visual, _, _) = match (p, &self.body) {
            (Place::Body(_), Some(b)) => (b.scroller.clone(), b.hover.visual.cast()?, x - b.area.x, y - b.area.y + b.scroll),
            _ => (self.root.clone(), self.chrome.visual.cast()?, x, y),
        };
        let v = play::bloom(cx.gfx, px(r, k), q * k, (x * k, y * k), light, time)?;
        host.Children()?.InsertAbove(&v, &above)?;
        self.gone.push((host, v.cast()?, Instant::now() + time));
        Ok(())
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        if let Some(w) = &self.wave {
            let _ = w.2.set(v, time);
        }
    }
    /// Let a title too long for its place pass by once more.
    pub fn pass_title(&self) {
        if let Some(m) = &self.marquee {
            let _ = m.2.pass(Duration::from_millis(150));
        }
    }
    pub fn has_wave(&self) -> bool {
        self.wave.is_some()
    }

    /// What is at a point of the page. Later spots lie on top of earlier ones.
    pub fn hit(&self, x: f32, y: f32) -> Option<Place> {
        if let Some(b) = self.body.as_ref().filter(|b| b.area.contains(x, y)) {
            let (bx, by) = (x - b.area.x, y - b.area.y + b.scroll);
            return b.out.spots.iter().rposition(|s| s.contains(bx, by)).map(Place::Body);
        }
        self.out.spots.iter().rposition(|s| s.contains(x, y)).map(Place::Chrome)
    }
    pub fn spot(&self, p: Place) -> Option<&Spot> {
        match p {
            Place::Chrome(i) => self.out.spots.get(i),
            Place::Body(i) => self.body.as_ref()?.out.spots.get(i),
        }
    }
    /// Where a spot is on the page, scrolling included.
    pub fn place(&self, p: Place) -> Option<Rect> {
        let r = self.spot(p)?.r;
        Some(match (p, &self.body) {
            (Place::Body(_), Some(b)) => r.offset(b.area.x, b.area.y - b.scroll),
            _ => r,
        })
    }
    /// Whether something in the scrolled part can be seen.
    pub fn in_view(&self, r: Rect) -> bool {
        self.body.as_ref().is_none_or(|b| r.bottom() > b.area.y + 2.0 && r.y < b.area.bottom() - 2.0)
    }
    /// All places in reading order: what is above the scrolled part, the part itself, the rest.
    pub fn order(&self) -> Vec<Place> {
        let chrome = (0..self.out.spots.len()).map(Place::Chrome);
        let Some(b) = &self.body else { return chrome.collect() };
        let (top, bottom): (Vec<_>, Vec<_>) = chrome.partition(|p| matches!(p, Place::Chrome(i) if self.out.spots[*i].r.y < b.area.y));
        top.into_iter().chain((0..b.out.spots.len()).map(Place::Body)).chain(bottom).collect()
    }
    /// The place of a field's text on the page and the size of its letters.
    pub fn edit(&self, f: Field) -> Option<(Rect, f32)> {
        let find = |o: &Out| o.edits.iter().find(|e| e.0 == f).map(|e| (e.1, e.2));
        find(&self.out).or_else(|| {
            let b = self.body.as_ref()?;
            find(&b.out).map(|(r, s)| (r.offset(b.area.x, b.area.y - b.scroll), s))
        })
    }
    /// The caret on the page, for input methods.
    pub fn caret(&self) -> Option<Rect> {
        self.out.caret.or_else(|| {
            let b = self.body.as_ref()?;
            b.out.caret.map(|r| r.offset(b.area.x, b.area.y - b.scroll))
        })
    }

    /// The highlight goes off and on again. Returns how long that takes.
    pub fn blink(&self) -> Result<Duration> {
        self.hover.as_ref().map_or(Ok(Duration::ZERO), |f| f.blink())
    }
    pub fn hover(&mut self, cx: &Cx, p: Option<Place>) -> Result<()> {
        let k = cx.scale;
        let glow = p.and_then(|p| self.spot(p).and_then(|s| Some((p, s.r, s.glow?))));
        let (time, spring) = if self.quick { (Duration::ZERO, None) } else { (cx.motion.content_in().mul_f32(0.6), cx.motion.feedback()) };
        // Within a list the highlight slides, across the page it does not.
        let near = |f: &Frame, r: Rect| {
            spring.filter(|_| {
                f.at().is_some_and(|a| (a.w - r.w).abs() < 1.0 && (a.cx() - r.cx()).abs().min((a.cy() - r.cy()).abs()) < 1.0 && (a.cx() - r.cx()).hypot(a.cy() - r.cy()) < r.w.max(r.h) * 1.6)
            })
        };
        let mut done = [false; 2];
        match glow {
            Some((Place::Chrome(_), r, q)) => {
                if self.hover.is_none() {
                    let f = Frame::new(cx.gfx, (self.size.w, self.size.h), 0.0, self.pal.glow)?;
                    self.root.Children()?.InsertAbove(&f.visual, &self.chrome.visual)?;
                    self.hover = Some(f);
                }
                let f = self.hover.as_ref().unwrap();
                let r = px(r, k);
                f.go(r, q * k, near(f, r), time)?;
                done[0] = true;
            }
            Some((Place::Body(_), r, q)) => {
                if let Some(b) = &self.body {
                    let r = px(r, k);
                    b.hover.go(r, q * k, near(&b.hover, r), time)?;
                    done[1] = true;
                }
            }
            None => {}
        }
        if let Some(f) = self.hover.as_ref().filter(|_| !done[0]) {
            f.hide(time)?;
        }
        if let Some(b) = self.body.as_ref().filter(|_| !done[1]) {
            b.hover.hide(time)?;
        }
        Ok(())
    }

    /// The frame that shows where the keyboard is.
    pub fn focus(&mut self, cx: &Cx, w: &What, p: Option<Place>) -> Result<()> {
        if let Some(f) = &self.focus {
            f.hide(Duration::ZERO)?;
        }
        if let Some(f) = self.body.as_ref().and_then(|b| b.focus.as_ref()) {
            f.hide(Duration::ZERO)?;
        }
        let Some((p, r, q)) = p.and_then(|p| self.spot(p).map(|s| (p, s.r, s.glow.unwrap_or(10.0)))) else { return Ok(()) };
        let k = cx.scale;
        let pal = self.pal;
        let make = |w: f32, h: f32| Frame::new(cx.gfx, (w, h), (2.0 * k).round(), pal.text);
        match p {
            Place::Chrome(_) => {
                if self.focus.is_none() {
                    let f = make(self.size.w, self.size.h)?;
                    self.root.Children()?.InsertAtTop(&f.visual)?;
                    self.focus = Some(f);
                }
                self.focus.as_ref().unwrap().go(px(r, k), q * k, None, Duration::ZERO)
            }
            Place::Body(_) => {
                let Some(b) = &mut self.body else { return Ok(()) };
                if b.focus.is_none() {
                    let f = make(b.area.w * k, b.total * k)?;
                    b.scroller.Children()?.InsertAtTop(&f.visual)?;
                    b.focus = Some(f);
                }
                b.focus.as_ref().unwrap().go(px(r, k), q * k, None, Duration::ZERO)?;
                b.show(cx, w, r)
            }
        }
    }

    /// Bring what is selected in the scrolled part into view.
    pub fn reveal(&mut self, cx: &Cx, w: &What) -> Result<()> {
        match self.body.as_mut().and_then(|b| Some((b.out.ring.or(b.out.choice)?.0, b))) {
            Some((r, b)) => b.show(cx, w, r),
            None => Ok(()),
        }
    }
    /// Returns whether there was anything to scroll. The pointer may be anywhere on the page.
    /// `fine`: a finger on a touchpad. It is followed at once, and can pull the content a little beyond its ends.
    pub fn scroll(&mut self, cx: &Cx, w: &What, by: f32, fine: bool) -> Result<bool> {
        let Some(b) = self.body.as_mut().filter(|b| b.limit() > 0.0) else { return Ok(false) };
        if !fine || cx.motion.reduced {
            let spring = cx.motion.follow().map(|s| Spring::new(s.omega, 1.0));
            return b.go(cx, w, b.scroll + by, spring).map(|_| true);
        }
        let now = Instant::now();
        let to = b.scroll + by;
        let past = if b.slack.relaxes(now, by) { by } else { to - to.clamp(0.0, b.limit()) };
        b.go(cx, w, to - past, None)?;
        if past == 0.0 {
            b.slack.rest();
            return Ok(true);
        }
        let x = b.slack.pull(now, past, (b.area.h * 0.22).min(110.0));
        glide(&b.scroller, 0.0, -((b.scroll + x) * cx.scale).round(), None)?;
        glide(&b.scroller, 0.0, -(b.scroll * cx.scale).round(), Some(Slack::back()))?;
        Ok(true)
    }

    fn leave(&self, time: Duration) -> Result<()> {
        fade(&self.root, None, 0.0, time, Duration::ZERO)?;
        fade(&self.above, None, 0.0, time, Duration::ZERO)
    }
    fn remove(&self, glass: &Glass) {
        let _ = glass.content.Children().and_then(|c| c.Remove(&self.root));
        let _ = glass.above.Children().and_then(|c| c.Remove(&self.above));
    }
    fn tick(&mut self, now: Instant) -> Option<Instant> {
        // Touching the compositor without need would wake this thread again, forever.
        self.gone.retain(|(host, v, t)| {
            if now >= *t {
                let _ = host.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        self.gone.iter().map(|g| g.2).min()
    }
}

pub struct Surface {
    pub what: What,
    key: String,
    pub glass: Glass,
    pub page: Page,
    old: Vec<(Page, Instant)>,
    /// Where it is or is heading, in units of the interface.
    pub rect: Rect,
    /// How much larger the glass is at the left, top, right and bottom while the icons on it are magnified.
    wider: Cell<[f32; 4]>,
    joined: Cell<bool>,
    /// It hangs from the upper edge of the screen.
    hangs: bool,
}

impl Surface {
    /// `anchor`: the point that stays while the glass grows.
    pub fn new(cx: &Cx, style: &GlassStyle, overlay: (f32, f32), what: &What, r: Rect, anchor: (f32, f32)) -> Result<Surface> {
        let glass = Glass::new(cx.gfx, overlay)?;
        if matches!(what, What::Menu(_)) {
            glass.over()?;
        }
        glass.coat(Self::coat(cx.st, what))?;
        let hangs = cx.st.hangs(what);
        glass.flush(hangs)?;
        glass.style(style, &cx.st.pal)?;
        glass.set_anchor(anchor.0, anchor.1)?;
        let mut s =
            Surface { what: what.clone(), key: views::key(cx.st, what), page: Page::new(cx, &glass)?, glass, old: vec![], rect: r, wider: Cell::new([0.0; 4]), joined: Cell::new(false), hangs };
        s.glass.shade(s.dark(r), Duration::ZERO)?;
        s.glass.move_to(s.shape(cx.scale, r), None)?;
        s.page.paint(cx, &s.glass, what, r)?;
        Ok(s)
    }
    fn shape(&self, k: f32, r: Rect) -> Shape {
        let [left, top, right, bottom] = self.wider.get();
        Shape { rect: px(rect(r.x - left, r.y - top, r.w + left + right, r.h + top + bottom), k), radius: if self.hangs { views::live::radius(r.h) } else { views::radius(&self.what, r.h) } * k }
    }
    /// The parts of a menu bar lie on it and need no glass of their own.
    pub fn coat(st: &State, w: &What) -> Coat {
        match w {
            _ if st.inky(w) => Coat::Ink,
            What::Island(Island::Menu) => Coat::Flat,
            What::Island(Island::Pill | Island::Second) if st.island() => Coat::Full,
            What::Island(Island::Apps) => Coat::Full,
            What::Island(Island::Pill) if crate::layout::banner(st) => Coat::Full,
            What::Island(_) if st.mac() => Coat::Bare,
            // What comes out as a fan lies on the desktop.
            What::Stack(key, dir) if views::stack::way(st, key, dir) == Spread::Fan => Coat::Bare,
            _ => Coat::Full,
        }
    }
    /// The island lies in the bar while it is small, and above everything once it has grown.
    fn dark(&self, r: Rect) -> f32 {
        if matches!(self.what, What::Island(Island::Pill | Island::Second)) && r.y < crate::layout::MENU_H && r.h <= crate::layout::MENU_H {
            0.0
        } else {
            1.0
        }
    }
    /// Make room at both ends for icons that have grown.
    pub fn widen(&self, by: [f32; 4], k: f32, spring: Option<Spring>) -> Result<()> {
        if self.wider.replace(by) == by {
            return Ok(());
        }
        self.glass.move_to(self.shape(k, self.rect), spring)
    }
    /// Head for another place without painting anything.
    pub fn slip(&self, r: Rect, k: f32, spring: Option<Spring>) -> Result<()> {
        self.glass.move_to(self.shape(k, r), spring)
    }
    /// Hang on to that one like a drop until they are `reach` pixels apart.
    pub fn join(&self, to: &Surface, reach: f32) -> Result<()> {
        if self.joined.replace(true) {
            return Ok(());
        }
        self.glass.neck(&to.glass, reach, Color::BLACK)
    }
    /// Be somewhere else at once.
    pub fn slide(&mut self, r: Rect, k: f32) -> Result<()> {
        if self.rect == r {
            return Ok(());
        }
        self.rect = r;
        self.glass.move_to(self.shape(k, r), None)
    }
    /// Where the page is just now, in pixels: it moves with the glass.
    pub fn origin(&self, now: Instant) -> (f32, f32) {
        let (r, (ax, ay)) = (self.glass.shape(now).rect, self.glass.anchor());
        (r.x + (r.w - self.page.size.w) * ax, r.y + (r.h - self.page.size.h) * ay)
    }
    /// Show `what` at `r`. Paints only when `dirty` touches what is shown.
    pub fn update(&mut self, cx: &Cx, what: &What, r: Rect, dirty: u32, spring: Option<Spring>) -> Result<()> {
        let key = views::key(cx.st, what);
        let same = self.key == key && (self.what == *what || views::flows(&self.what, what));
        let other = self.what != *what;
        // From one room of the island to the next, where the row at the top is to stay as it is.
        let rooms = !other && *what == What::Live;
        self.what = what.clone();
        let sized = (px(r, cx.scale).w, px(r, cx.scale).h) != (self.page.size.w, self.page.size.h);
        if !same {
            self.key = key;
            let ring = self.page.ring.as_ref().and_then(|f| f.at());
            let mut next = Page::new(cx, &self.glass)?;
            // The selection frame crosses over from the old page.
            if let Some(at) = ring {
                let f = Frame::new(cx.gfx, (px(r, cx.scale).w, px(r, cx.scale).h), (2.0 * cx.scale).round(), cx.st.pal.accent)?;
                f.go(at, 12.0 * cx.scale, None, Duration::ZERO)?;
                next.root.Children()?.InsertAtTop(&f.visual)?;
                next.size = px(r, cx.scale);
                self.glass.pin(&next.root, next.size.w, next.size.h)?;
                self.glass.pin(&next.above, next.size.w, next.size.h)?;
                next.ring = Some(f);
            }
            next.paint(cx, &self.glass, what, r)?;
            let (out, into) = (cx.motion.content_out(), cx.motion.content_in());
            if !into.is_zero() {
                let (ax, ay) = self.glass.anchor();
                for v in [&next.root, &next.above] {
                    fade(v, Some(0.0), 1.0, into, if rooms { Duration::ZERO } else { out.mul_f32(0.5) })?;
                    // It opens up together with the glass.
                    v.SetCenterPoint(Vector3 { X: next.size.w * ax, Y: next.size.h * ay, Z: 0.0 })?;
                    if !rooms {
                        zoom(v, Some(0.95), 1.0, into * 3)?;
                    }
                }
            }
            let was = std::mem::replace(&mut self.page, next);
            let out = if rooms { into.mul_f32(0.6) } else { out };
            was.leave(out)?;
            self.old.push((was, Instant::now() + out));
        } else if sized || other || dirty & views::topics(what) != 0 {
            self.page.paint(cx, &self.glass, what, r)?;
        }
        self.rect = r;
        self.glass.coat(Self::coat(cx.st, what))?;
        if cx.st.island() {
            self.glass.shade(self.dark(r), cx.motion.popover())?;
        }
        self.glass.move_to(self.shape(cx.scale, r), spring)
    }
    /// Colours or sizes changed: start over, without a transition.
    pub fn redo(&mut self, cx: &Cx, style: &GlassStyle) -> Result<()> {
        self.glass.coat(Self::coat(cx.st, &self.what))?;
        self.hangs = cx.st.hangs(&self.what);
        self.glass.flush(self.hangs)?;
        self.glass.style(style, &cx.st.pal)?;
        for (p, _) in self.old.drain(..) {
            p.remove(&self.glass);
        }
        let mut next = Page::new(cx, &self.glass)?;
        next.paint(cx, &self.glass, &self.what, self.rect)?;
        std::mem::replace(&mut self.page, next).remove(&self.glass);
        Ok(())
    }
    /// A point of the overlay as a point of the page, if it is on this glass.
    pub fn local(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        self.rect.contains(x, y).then_some((x - self.rect.x, y - self.rect.y))
    }
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let glass = &self.glass;
        self.old.retain(|(p, t)| {
            if now >= *t {
                p.remove(glass);
            }
            now < *t
        });
        let a = self.glass.tick(now).ok().flatten();
        let b = self.page.tick(now);
        self.old.iter().map(|o| o.1).chain(a).chain(b).min()
    }
}
