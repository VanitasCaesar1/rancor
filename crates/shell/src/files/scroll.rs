//! Content that may be taller than any screen. It is painted in bands, and only those near the view
//! exist; the compositor moves them, so scrolling through what is painted costs nothing.
use rancor_compose::parts::{glide, Frame};
use rancor_compose::{Gfx, Layer, Painter};
use rancor_core::color::Color;
use rancor_core::{rect, Rect};
use rancor_motion::{Animated, Slack, Spring};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

const BAND: f32 = 320.0;
/// Painted beyond the edges of the view, so that a small movement finds something there.
const SPARE: f32 = 90.0;

pub struct Scroll {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    body: ContainerVisual,
    /// Lies on the content and moves with it.
    pub above: ContainerVisual,
    /// What is painted, and whether it has to be painted again.
    bands: RefCell<BTreeMap<i32, (Layer, bool)>>,
    unused: RefCell<Vec<Layer>>,
    pub view: Rect,
    /// Covered by bars at the top and the bottom.
    pub pad: (f32, f32),
    /// Height of the content without `pad`.
    pub total: f32,
    scale: f32,
    y: Animated,
    slack: Slack,
    bar: Frame,
    bar_on: bool,
}

impl Scroll {
    pub fn new(gfx: &Rc<Gfx>, dark: bool) -> Result<Scroll> {
        let c = &gfx.compositor;
        let (root, body, above) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        root.SetClip(&c.CreateInsetClip()?)?;
        root.Children()?.InsertAtTop(&body)?;
        root.Children()?.InsertAtTop(&above)?;
        let bar = Frame::new(gfx, (1.0, 1.0), 0.0, if dark { Color::WHITE.alpha(0.42) } else { Color::BLACK.alpha(0.38) })?;
        Ok(Scroll {
            gfx: gfx.clone(),
            root,
            body,
            above,
            bands: Default::default(),
            unused: Default::default(),
            view: Rect::default(),
            pad: (0.0, 0.0),
            total: 0.0,
            scale: 1.0,
            y: Animated::new(0.0),
            slack: Slack::default(),
            bar,
            bar_on: false,
        })
    }
    /// The bar belongs above whatever covers the content.
    pub fn bar(&self) -> &ShapeVisual {
        &self.bar.visual
    }
    fn band(&self) -> f32 {
        (BAND * self.scale).round() / self.scale
    }
    pub fn place(&mut self, view: Rect, pad: (f32, f32), total: f32, scale: f32) -> Result<()> {
        self.slide(view, pad, total, scale, None)
    }
    /// The same, but it moves there sideways.
    pub fn slide(&mut self, view: Rect, pad: (f32, f32), total: f32, scale: f32, on: Option<Spring>) -> Result<()> {
        let was = (self.view, self.scale);
        if (view.w, scale) != (self.view.w, self.scale) {
            for (l, _) in self.bands.take().into_values() {
                self.body.Children()?.Remove(&l.visual)?;
            }
        }
        let k = scale / self.scale;
        let y = self.y.target() * k;
        (self.view, self.pad, self.total, self.scale) = (view, pad, total, scale);
        // One that is on its way there is left alone.
        if (was.0.x, was.0.y, was.1) != (view.x, view.y, scale) || was.0.w == 0.0 {
            glide(&self.root, (view.x * scale).round(), (view.y * scale).round(), on.filter(|_| was.0.w > 0.0))?;
        }
        self.root.SetSize(Vector2 { X: (view.w * scale).round(), Y: (view.h * scale).round() })?;
        self.bar.visual.SetSize(Vector2 { X: view.right() * scale, Y: view.bottom() * scale })?;
        let y = y.clamp(0.0, self.most());
        if y != self.y.target() || k != 1.0 {
            self.y.set(y);
            self.follow(None)?;
        }
        Ok(())
    }
    /// The lowest place to be, in pixels.
    fn most(&self) -> f32 {
        ((self.total + self.pad.0 + self.pad.1 - self.view.h).max(0.0) * self.scale).round()
    }
    pub fn y(&self) -> f32 {
        self.y.value(Instant::now()) / self.scale
    }
    pub fn goal(&self) -> f32 {
        self.y.target() / self.scale
    }
    pub fn scrolls(&self) -> bool {
        self.most() > 0.0
    }
    pub fn to(&mut self, y: f32, on: Option<Spring>) -> Result<bool> {
        let to = (y * self.scale).round().clamp(0.0, self.most());
        if to == self.y.target() {
            return Ok(false);
        }
        let now = Instant::now();
        // From far away it comes from nearby: nobody can read what rushes by, and it would all have to be painted.
        let far = self.view.h * self.scale * 1.5;
        let at = self.y.value(now);
        if on.is_some() && (to - at).abs() > far {
            self.y.set(to - (to - at).signum() * far);
            glide(&self.body, 0.0, -self.y.target(), None)?;
            glide(&self.above, 0.0, -self.y.target(), None)?;
        }
        self.y.go(now, to, on);
        self.follow(on)?;
        Ok(true)
    }
    pub fn by(&mut self, d: f32, on: Option<Spring>) -> Result<bool> {
        self.to(self.goal() + d, on)
    }
    /// The wheel: whole notches glide, but a finger on a touchpad speaks in small steps and is followed at once.
    /// It can also pull the content a little beyond its ends.
    pub fn wheel(&mut self, d: i32, motion: &rancor_motion::Motion) -> Result<()> {
        let by = -d as f32 * 0.9;
        if d % 120 == 0 || motion.reduced {
            return self.by(by, motion.follow().map(|_| Spring::new(26.0, 1.0))).map(|_| ());
        }
        let now = Instant::now();
        let to = self.goal() + by;
        let past = if self.slack.relaxes(now, by) { by } else { to - to.clamp(0.0, self.most() / self.scale) };
        if past == 0.0 || !self.scrolls() {
            self.slack.rest();
            return self.by(by, None).map(|_| ());
        }
        self.by(by - past, None)?;
        let x = self.slack.pull(now, past, (self.view.h * 0.22).min(140.0));
        for v in [&self.body, &self.above] {
            glide(v, 0.0, -(self.y.target() + x * self.scale).round(), None)?;
            glide(v, 0.0, -self.y.target(), Some(Slack::back()))?;
        }
        Ok(())
    }
    /// Bring a part of the content into view.
    pub fn show(&mut self, from: f32, to: f32, on: Option<Spring>) -> Result<bool> {
        let (top, low) = (self.goal(), self.goal() + self.view.h - self.pad.0 - self.pad.1);
        if from < top {
            self.to(from, on)
        } else if to > low {
            self.to(to - (low - top), on)
        } else {
            Ok(false)
        }
    }
    fn follow(&mut self, on: Option<Spring>) -> Result<()> {
        glide(&self.body, 0.0, -self.y.target(), on)?;
        glide(&self.above, 0.0, -self.y.target(), on)?;
        if self.bar_on {
            self.bar_to(on)?;
        }
        Ok(())
    }
    /// Where the bar runs, and how long its handle is.
    fn track(&self) -> (Rect, f32) {
        let v = &self.view;
        let t = rect(v.right() - 11.0, v.y + self.pad.0 + 3.0, 7.0, (v.h - self.pad.0 - self.pad.1 - 6.0).max(1.0));
        let all = self.total + self.pad.0 + self.pad.1;
        (t, (t.h * v.h / all.max(1.0)).clamp(28.0_f32.min(t.h), t.h))
    }
    pub fn handle(&self) -> Rect {
        let (t, h) = self.track();
        rect(t.x, t.y + (t.h - h) * self.y.target() / self.most().max(1.0), t.w, h)
    }
    fn bar_to(&self, on: Option<Spring>) -> Result<()> {
        let r = self.handle().scale(self.scale);
        self.bar.go(r, r.w / 2.0, on, Duration::from_millis(120))
    }
    pub fn show_bar(&mut self) -> Result<()> {
        self.bar_on = self.scrolls();
        if self.bar_on {
            self.bar_to(None)
        } else {
            self.hide_bar()
        }
    }
    pub fn hide_bar(&mut self) -> Result<()> {
        self.bar_on = false;
        self.bar.hide(Duration::from_millis(260))
    }
    /// The bar can be taken hold of.
    pub fn on_bar(&self, x: f32, y: f32) -> bool {
        self.scrolls() && self.bar_on && rect(self.view.right() - 14.0, self.view.y + self.pad.0, 14.0, self.view.h).contains(x, y)
    }
    /// The handle dragged by `d` from where it was at `from`.
    pub fn drag(&mut self, from: f32, d: f32) -> Result<bool> {
        let (t, h) = self.track();
        self.to(from + d * self.most() / self.scale / (t.h - h).max(1.0), None)
    }
    /// A point of the window as a place of the content; `None` outside the view or under a bar.
    pub fn inside(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let v = &self.view;
        rect(v.x, v.y + self.pad.0, v.w, v.h - self.pad.0 - self.pad.1).contains(x, y).then(|| self.at(x, y))
    }
    pub fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (x - self.view.x, y - self.view.y - self.pad.0 + self.y())
    }
    /// A place of the content as a place of the window.
    pub fn seen(&self, r: Rect) -> Rect {
        r.offset(self.view.x, self.view.y + self.pad.0 - self.goal())
    }
    pub fn spoil(&mut self) {
        self.bands.get_mut().values_mut().for_each(|b| b.1 = true);
    }
    /// Something between these heights of the content has changed.
    pub fn spoil_part(&mut self, from: f32, to: f32) {
        let h = self.band();
        let (a, b) = (((from + self.pad.0) / h).floor() as i32, ((to + self.pad.0) / h).floor() as i32);
        self.bands.get_mut().range_mut(a..=b.max(a)).for_each(|(_, b)| b.1 = true);
    }
    /// The heights of the content that are painted.
    pub fn alive(&self) -> (f32, f32) {
        let (now, goal) = (self.y(), self.goal());
        (now.min(goal) - SPARE - self.pad.0, now.max(goal) + self.view.h + SPARE - self.pad.0)
    }
    /// Paint what is missing. The painter's area is the content.
    pub fn paint(&self, mut draw: impl FnMut(&mut Painter)) -> Result<()> {
        if self.view.w < 1.0 || self.view.h < 1.0 {
            return Ok(());
        }
        let h = self.band();
        let (from, to) = self.alive();
        let end = (self.total + self.pad.0 + self.pad.1).max(1.0);
        let first = ((from + self.pad.0).max(0.0) / h).floor() as i32;
        let last = (((to + self.pad.0).min(end) - 0.01).max(0.0) / h).floor() as i32;
        let (mut bands, mut unused) = (self.bands.borrow_mut(), self.unused.borrow_mut());
        let away: Vec<i32> = bands.keys().copied().filter(|i| *i < first || *i > last).collect();
        for i in away {
            let (l, _) = bands.remove(&i).unwrap();
            self.body.Children()?.Remove(&l.visual)?;
            if unused.len() < 3 {
                unused.push(l);
            }
        }
        for i in first..=last {
            let fresh = !bands.contains_key(&i);
            if fresh {
                let l = match unused.pop() {
                    Some(l) => l,
                    None => self.gfx.layer()?,
                };
                l.visual.SetOffset(windows_numerics::Vector3 { X: 0.0, Y: (i as f32 * h * self.scale).round(), Z: 0.0 })?;
                self.body.Children()?.InsertAtTop(&l.visual)?;
                bands.insert(i, (l, true));
            }
            let (l, spoilt) = bands.get_mut(&i).unwrap();
            if *spoilt || l.stale() {
                let (w, top, total) = (self.view.w, self.pad.0, self.total);
                l.paint(w, h, self.scale, |p| p.inner(rect(0.0, top - i as f32 * h, w, total.max(1.0)), |p| draw(p)))?;
                *spoilt = false;
            }
        }
        Ok(())
    }
}
