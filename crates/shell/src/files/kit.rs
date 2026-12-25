//! What both windows are made of: painted panes with places to click, menus, buttons.
use super::win::Stage;
use super::Env;
use crate::ui::g;
use rancor_compose::parts::Frame;
use rancor_compose::{Align, Backdrop, Glass, GlassStyle, Layer, Painter, Shape, TextStyle};
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::i18n::plural;
use rancor_core::{rect, Rect};
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

pub fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle { size, weight, align, color, wrap: false }
}

pub struct Spot<A> {
    pub r: Rect,
    pub act: A,
    /// Corner radius of the light under the pointer; negative: none.
    pub glow: f32,
}

/// A part of the window that is painted as one. Everything in it is given in places of the window.
pub struct Pane<A> {
    pub layer: Layer,
    pub spots: Vec<Spot<A>>,
}
impl<A> Pane<A> {
    pub fn new(e: &Env) -> Result<Pane<A>> {
        Ok(Pane { layer: e.gfx.layer()?, spots: vec![] })
    }
    pub fn paint(&mut self, s: &Stage, at: Rect, draw: impl FnOnce(&mut Painter, &mut Vec<Spot<A>>)) -> Result<()> {
        let mut spots = vec![];
        self.layer.visual.SetOffset(Vector3 { X: (at.x * s.scale).round(), Y: (at.y * s.scale).round(), Z: 0.0 })?;
        self.layer.paint(at.w, at.h, s.scale, |p| p.inner(rect(-at.x, -at.y, s.w, s.hgt), |p| draw(p, &mut spots)))?;
        self.spots = spots;
        Ok(())
    }
}
pub fn spot<A>(v: &mut Vec<Spot<A>>, r: Rect, glow: f32, act: A) {
    v.push(Spot { r, act, glow });
}

/// A thin piece of glass for a group of buttons.
pub fn capsule(p: &Painter, c: &Palette, r: Rect) {
    let q = r.h / 2.0;
    p.fill(r, q, if c.dark { Color::WHITE.alpha(0.075) } else { Color::WHITE.alpha(0.72) });
    let w = |a: f32| Color::WHITE.alpha(if c.dark { a } else { a * 3.0 });
    if !c.dark {
        p.stroke(r.inset(-0.5, -0.5), q + 0.5, 1.0, Color::BLACK.alpha(0.07));
    }
    p.stroke_gradient(r.inset(0.5, 0.5), q, 1.0, &[(0.0, w(0.26)), (0.4, w(0.08)), (0.7, w(0.04)), (1.0, w(0.14))], true);
}
/// A glyph as a button of a capsule; faint when there is nothing to do.
pub fn glyph<A>(p: &Painter, c: &Palette, v: &mut Vec<Spot<A>>, r: Rect, icon: char, on: bool, act: A) {
    p.icon(icon, r, 14.0, if on { c.text } else { c.faint.alpha(c.faint.a * 0.6) });
    if on {
        spot(v, r.inset(2.0, 2.0), (r.h - 4.0) / 2.0, act);
    }
}

/// The three lights: close, put away, make big.
pub struct Lights {
    pub layer: Layer,
    pub r: [Rect; 3],
}
impl Lights {
    pub fn new(e: &Env) -> Result<Lights> {
        Ok(Lights { layer: e.gfx.layer()?, r: [Rect::default(); 3] })
    }
    pub fn all(&self) -> Rect {
        rect(self.r[0].x, self.r[0].y, self.r[2].right() - self.r[0].x, self.r[0].h)
    }
    /// `over`: the pointer is near them, so they show what they do.
    pub fn paint(&mut self, s: &Stage, c: &Palette, x: f32, y: f32, over: bool, active: bool) -> Result<()> {
        let d = 13.0;
        self.r = [0.0, 1.0, 2.0].map(|i| rect(x + i * 20.0, y, d, d));
        self.layer.visual.SetOffset(Vector3 { X: ((x - 2.0) * s.scale).round(), Y: ((y - 2.0) * s.scale).round(), Z: 0.0 })?;
        self.layer.paint(d * 3.0 + 18.0, d + 4.0, s.scale, |p| {
            for (i, (col, icon)) in [(0xff5f57, g::CLOSE), (0xfebc2e, '\u{E738}'), (0x28c840, if s.big() { g::MIDDLE } else { g::FULL })].into_iter().enumerate() {
                let r = rect(2.0 + i as f32 * 20.0, 2.0, d, d);
                let col = if active || over { rgb(col) } else { c.text.alpha(0.18) };
                p.fill(r, d / 2.0, col);
                p.stroke(r.inset(0.25, 0.25), d / 2.0, 0.5, Color::BLACK.alpha(0.16));
                if over {
                    p.icon(icon, r, 7.5, Color::BLACK.alpha(0.58));
                }
            }
        })
    }
}

pub enum Entry<A> {
    Do {
        glyph: Option<char>,
        label: String,
        keys: &'static str,
        act: A,
        ticked: bool,
    },
    Line,
    Head(String),
    /// One of a row of coloured dots.
    Dot {
        color: Color,
        on: bool,
        act: A,
    },
}
pub fn entry<A>(glyph: char, label: &str, keys: &'static str, act: A) -> Entry<A> {
    Entry::Do { glyph: Some(glyph), label: label.into(), keys, act, ticked: false }
}
pub fn tick<A>(on: bool, label: &str, act: A) -> Entry<A> {
    Entry::Do { glyph: None, label: label.into(), keys: "", act, ticked: on }
}

/// A menu of glass over the window.
pub struct Menu<A> {
    pub glass: Glass,
    _layer: Layer,
    lead: Frame,
    pub r: Rect,
    rows: Vec<Rect>,
    pub entries: Vec<Entry<A>>,
    pub at: Option<usize>,
    /// Opened by a press that has not been let go yet.
    pub fresh: bool,
}
const PAD: f32 = 6.0;
/// Where the dot with this number begins.
fn left_of(n: usize) -> f32 {
    PAD + 4.0 + n as f32 * 26.0
}
impl<A: Clone> Menu<A> {
    /// `at`: the upper left corner, or the upper right one. It stays inside the window.
    pub fn open(e: &Env, s: &Stage, at: (f32, f32), right: bool, entries: Vec<Entry<A>>) -> Result<Menu<A>> {
        let c = &e.pal;
        let sh = &e.gfx.shared;
        let wide = |t: &str, z| sh.measure(t, z, 400, None).0;
        let (mut w, mut h) = (170.0f32, PAD);
        let glyphs = entries.iter().any(|e| matches!(e, Entry::Do { glyph: Some(_), .. }));
        let ticks = entries.iter().any(|e| matches!(e, Entry::Do { glyph: None, .. }));
        let left = if glyphs || ticks { 32.0 } else { 12.0 };
        let mut rows = vec![];
        const DOT: f32 = 25.0;
        let mut dots = 0;
        for e in &entries {
            if matches!(e, Entry::Dot { .. }) {
                rows.push((h - if dots > 0 { DOT + 2.0 } else { 0.0 }, DOT));
                h += if dots > 0 { 0.0 } else { DOT + 2.0 };
                dots += 1;
                w = w.max(left_of(dots) + PAD);
                continue;
            }
            let (y, high) = (
                h,
                match e {
                    Entry::Do { label, keys, .. } => {
                        w = w.max(left + wide(label, 13.0) + if keys.is_empty() { 0.0 } else { 28.0 + wide(keys, 12.0) } + 26.0);
                        28.0
                    }
                    Entry::Dot { .. } => 0.0,
                    Entry::Line => 11.0,
                    Entry::Head(_) => 24.0,
                },
            );
            rows.push((y, high));
            h += high;
        }
        h += PAD;
        let x = if right { at.0 - w } else { at.0 };
        // Where there is no room below the pointer it opens upwards.
        let y = if at.1 + h > s.hgt - 8.0 { (at.1 - h).max(8.0).min((s.hgt - h - 8.0).max(8.0)) } else { at.1 };
        let r = rect(x.clamp(8.0, (s.w - w - 8.0).max(8.0)), y, w, h);
        let k = s.scale;
        let px = |r: Rect| rect((r.x * k).round(), (r.y * k).round(), (r.w * k).round(), (r.h * k).round());
        let glass = Glass::new(&e.gfx, (s.w * k, s.hgt * k))?;
        glass.over()?;
        glass.style(&GlassStyle::new(&e.gfx, if e.clear { Backdrop::Live } else { Backdrop::Solid }, k, if c.dark { 0.6 } else { 0.36 })?, c)?;
        glass.move_to(Shape { rect: px(r), radius: 13.0 * k }, None)?;
        let lead = Frame::new(&e.gfx, (s.w * k, s.hgt * k), 0.0, if c.dark { Color::WHITE.alpha(0.15) } else { Color::BLACK.alpha(0.08) })?;
        glass.content.Children()?.InsertAtTop(&lead.visual)?;
        let layer = e.gfx.layer()?;
        layer.visual.SetOffset(Vector3 { X: px(r).x, Y: px(r).y, Z: 0.0 })?;
        layer.paint(r.w, r.h, k, |p| {
            let mut n = 0;
            for (e, (y, high)) in entries.iter().zip(&rows) {
                let row = rect(PAD, *y, w - 2.0 * PAD, *high);
                match e {
                    Entry::Dot { color, on, .. } => {
                        let r = rect(left_of(n), *y, DOT, DOT).center(15.0, 15.0);
                        n += 1;
                        p.fill(r, 7.5, *color);
                        p.stroke(r.inset(0.5, 0.5), 7.0, 1.0, Color::BLACK.alpha(0.16));
                        if *on {
                            p.icon(g::CHECK, r, 8.5, Color::WHITE);
                        }
                    }
                    Entry::Line => p.fill(rect(row.x + 8.0, row.cy() - 0.5, row.w - 16.0, 1.0), 0.0, c.line),
                    Entry::Head(t) => p.text(t, rect(row.x + 9.0, row.y, row.w - 18.0, row.h), style(11.5, 600, c.dim, Align::Left)),
                    Entry::Do { glyph, label, keys, ticked, .. } => {
                        match glyph {
                            Some(gl) => p.icon(*gl, rect(row.x + 4.0, row.y, 22.0, row.h), 14.0, c.text),
                            None if *ticked => p.icon(g::CHECK, rect(row.x + 4.0, row.y, 22.0, row.h), 12.0, c.text),
                            _ => {}
                        }
                        p.text(label, rect(left, row.y, row.right() - left - 8.0, row.h), style(13.0, 400, c.text, Align::Left));
                        p.text(keys, rect(left, row.y, row.right() - left - 10.0, row.h), style(12.0, 400, c.dim, Align::Right));
                    }
                }
            }
        })?;
        glass.content.Children()?.InsertAtTop(&layer.visual)?;
        glass.pop_in(((if right { r.right() } else { r.x }) * k, (if y < at.1 { r.bottom() } else { r.y }) * k), 1.0, e.motion.popover().mul_f32(0.6))?;
        let mut n = 0;
        let place = |(e, (y, high)): (&Entry<A>, (f32, f32))| match e {
            Entry::Dot { .. } => {
                n += 1;
                rect(r.x + left_of(n - 1), r.y + y, DOT, DOT)
            }
            _ => rect(r.x + PAD, r.y + y, w - 2.0 * PAD, high),
        };
        let rows = entries.iter().zip(rows).map(place).collect();
        Ok(Menu { glass, _layer: layer, lead, r, rows, entries, at: None, fresh: true })
    }
    fn can(&self, i: usize) -> bool {
        matches!(self.entries.get(i), Some(Entry::Do { .. } | Entry::Dot { .. }))
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.rows.iter().position(|r| r.contains(x, y)).filter(|i| self.can(*i))
    }
    pub fn point(&mut self, i: Option<usize>, k: f32) -> Result<()> {
        if self.at == i {
            return Ok(());
        }
        self.at = i;
        match i {
            // At once: a menu that lags behind the pointer feels heavy.
            Some(i) => {
                self.lead.hide(Duration::ZERO)?;
                self.lead.go(self.rows[i].scale(k), 7.0 * k, None, Duration::ZERO)
            }
            None => self.lead.hide(Duration::from_millis(80)),
        }
    }
    pub fn step(&mut self, up: bool, k: f32) -> Result<()> {
        let n = self.entries.len();
        let from = self.at.unwrap_or(if up { 0 } else { n - 1 });
        let next = (1..=n).map(|d| if up { (from + n * 2 - d) % n } else { (from + d) % n }).find(|i| self.can(*i));
        self.point(next, k)
    }
    pub fn act(&self, i: usize) -> Option<A> {
        match self.entries.get(i) {
            Some(Entry::Do { act, .. } | Entry::Dot { act, .. }) => Some(act.clone()),
            _ => None,
        }
    }
}

/// The text of a field with its selection. Answers where the caret is.
pub fn edit(p: &mut Painter, c: &Palette, t: &rancor_core::edit::TextBox, a: Rect, size: f32) -> Rect {
    let x = |at: usize| p.measure(&t.before(at), size, 400);
    let caret = x(t.caret);
    let (from, to) = t.selection();
    let shift = shift(p.shared(), t, a.w, size);
    let marked = (from != to).then(|| (x(from), x(to)));
    p.clip(a.inset(-1.0, 0.0));
    if let Some((l, r)) = marked {
        p.fill(rect(a.x + l - shift, a.cy() - size * 0.72, r - l, size * 1.44), 3.0, c.accent.alpha(0.38));
    }
    p.text(&t.text, rect(a.x - shift, a.y, a.w + shift + 2000.0, a.h), style(size, 400, c.text, Align::Left));
    p.unclip();
    rect(a.x + caret - shift, a.cy() - size * 0.7, 1.5, size * 1.4)
}
/// How far the text of a field is pushed to the left, so that the caret stays in sight.
pub fn shift(sh: &rancor_compose::painter::Shared, t: &rancor_core::edit::TextBox, w: f32, size: f32) -> f32 {
    (sh.measure(&t.before(t.caret), size, 400, None).0 - w + 4.0).max(0.0)
}
/// Keys every field knows. `None`: not one of them.
pub fn edit_key(t: &mut rancor_core::edit::TextBox, k: u16, win: isize) -> Option<()> {
    use rancor_core::edit::Move;
    use rancor_platform::clipboard::{read, write, Clip};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let (ctrl, shift) = (crate::win::held(VK_CONTROL), crate::win::held(VK_SHIFT));
    match VIRTUAL_KEY(k) {
        VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
        VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
        VK_HOME => t.go(Move::Start, shift),
        VK_END => t.go(Move::End, shift),
        VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
        VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
        VK_A if ctrl => t.select_all(),
        VK_C | VK_X if ctrl => {
            let s = t.selected();
            if !s.is_empty() {
                write(win, &Clip::Text(s));
                if k == VK_X.0 {
                    t.insert("");
                }
            }
        }
        VK_V if ctrl => {
            if let Some(Clip::Text(s)) = read(win) {
                t.insert(&s);
            }
        }
        _ => return None,
    }
    Some(())
}

/// Put a visual on top of the others.
pub fn above(root: &ContainerVisual, v: &impl Interface) -> Result<()> {
    root.Children()?.InsertAtTop(&v.cast::<Visual>()?)
}

/// How big something is; what is tiny counts as well.
pub fn size(n: u64) -> String {
    if n < 1000 {
        plural(n, "byte", "bytes", ["bajt", "bajty", "bajtów"])
    } else {
        crate::ui::bytes(n)
    }
}
