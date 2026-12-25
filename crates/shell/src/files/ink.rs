//! Drawing on a picture in the preview: the tools, the row they are in, and the marks as they are
//! painted. What there is to calculate is in `rancor_core::marks`.
use super::kit::{self, spot, style, Pane};
use super::look::Act;
use super::win::Stage;
use super::Env;
use crate::ui::g;
use rancor_compose::painter::Shared;
use rancor_compose::{Align, Bitmap, Gfx, Layer, Painter, TextStyle};
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::i18n::tr;
use rancor_core::marks::{edges, head, pulled, At, Edges, Mark, Shape, Sheet};
use rancor_core::snap::span;
use rancor_core::{rect, Rect};
use rancor_platform::clipboard::{self, Clip};
use rancor_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::Result;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::UI::Composition::ContainerVisual;
use windows_numerics::Vector3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pen,
    Marker,
    Arrow,
    Line,
    Box,
    Oval,
    Text,
    Hide,
    Crop,
}
const TOOLS: [Tool; 10] = [Tool::Select, Tool::Pen, Tool::Marker, Tool::Arrow, Tool::Line, Tool::Box, Tool::Oval, Tool::Text, Tool::Hide, Tool::Crop];
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Tool(Tool),
    Color(usize),
    Width(usize),
    Undo,
    Redo,
}
const COLORS: [u32; 8] = [0xff3b30, 0xff9500, 0xffcc00, 0x34c759, 0x0a84ff, 0xaf52de, 0x1c1c1e, 0xffffff];
/// How wide lines are, and how large writing, as it is seen when the whole picture is.
const WIDTHS: [f32; 3] = [2.5, 4.5, 8.0];
const SIZES: [f32; 3] = [16.0, 24.0, 40.0];
const REACH: f32 = 7.0;
const ROW: f32 = 46.0;
/// In a window narrower than this, the row becomes two.
const WIDE: f32 = 790.0;

enum Grab {
    /// A new one follows the pointer.
    Draw(usize),
    Shift(usize, At),
    Grip(usize, usize),
    /// Edges of the part that stays, as it was when the pointer was there.
    Crop(Edges, Rect, At),
}

pub struct Ink {
    pub sheet: Sheet,
    pub tool: Tool,
    color: usize,
    width: usize,
    grab: Option<Grab>,
    chosen: Option<usize>,
    typing: Option<usize>,
    crop: Rect,
    /// All marks but the one that is being changed, then that one, then what is only there to work with.
    done: Layer,
    live: Layer,
    guide: Layer,
    pub bar: Pane<Act>,
    /// The picture as the file has it.
    pub full: Option<Rc<Pixels>>,
    blurs: RefCell<HashMap<[i32; 4], Rc<Bitmap>>>,
    /// Where a pixel of the picture is in the window: the upper left one, and how large each is.
    pub place: (f32, f32, f32),
    /// Units for a pixel while all of the picture is to be seen.
    pub unit: f32,
    shown: Option<usize>,
    pub dirty: bool,
    pub light: bool,
}

fn text_style(size: f32, color: Color) -> TextStyle {
    TextStyle { wrap: true, ..style(size, 650, color, Align::Left) }
}
const ENDLESS: f32 = 60_000.0;
/// How large the writing is.
fn measure(sh: &Shared, t: &str, size: f32) -> At {
    let t = if t.is_empty() || t.ends_with('\n') { &format!("{t}|") } else { t };
    let (w, h) = sh.rich_size(t, size, 650, Some(ENDLESS), &[]);
    (w.ceil() + 2.0, h.ceil())
}
fn draw(p: &mut Painter, m: &Mark, blur: Option<Rc<Bitmap>>) {
    let (c, w) = (rgb(COLORS[m.color % COLORS.len()]), m.width);
    match &m.shape {
        Shape::Pen(v) => p.pen(v, w, c),
        Shape::Marker(v) => p.pen(v, w, c.alpha(0.42)),
        Shape::Arrow(a, b) => {
            let (shaft, tip) = head(*a, *b, w);
            p.line(*a, shaft, w, c);
            p.shape(&tip, w * 0.35, &[(0.0, c), (1.0, c)], (0.0, c));
        }
        Shape::Line(a, b) => p.line(*a, *b, w, c),
        Shape::Box(a, b) => p.stroke(span(*a, *b).inset(-w / 2.0, -w / 2.0), w, w, c),
        Shape::Oval(a, b) => p.oval(span(*a, *b).inset(-w / 2.0, -w / 2.0), w, c),
        Shape::Text(a, t, s) => p.rich(t, rect(a.0, a.1, ENDLESS, s.1), text_style(w, c), &[]),
        Shape::Hide(a, b) => match blur {
            Some(b2) => p.image(&b2, span(*a, *b), 0.0, 1.0),
            None => p.fill(span(*a, *b), 0.0, rgb(0x808085)),
        },
    }
}

impl Ink {
    pub fn new(e: &Env, size: At) -> Result<Ink> {
        let sheet = Sheet::new(size);
        let layer = || e.gfx.layer();
        Ok(Ink {
            crop: sheet.all(),
            sheet,
            tool: Tool::Arrow,
            color: 0,
            width: 1,
            grab: None,
            chosen: None,
            typing: None,
            done: layer()?,
            live: layer()?,
            guide: layer()?,
            bar: Pane::new(e)?,
            full: None,
            blurs: RefCell::default(),
            place: (0.0, 0.0, 1.0),
            unit: 1.0,
            shown: None,
            dirty: true,
            light: true,
        })
    }
    /// `holder` moves with the picture, `page` with the window.
    pub fn enter(&self, holder: &ContainerVisual, page: &ContainerVisual) -> Result<()> {
        for l in [&self.done, &self.live] {
            kit::above(holder, &l.visual)?;
        }
        kit::above(page, &self.guide.visual)?;
        kit::above(page, &self.bar.layer.visual)
    }
    pub fn leave(&self, holder: &ContainerVisual, page: &ContainerVisual) -> Result<()> {
        for l in [&self.done, &self.live] {
            holder.Children()?.Remove(&l.visual)?;
        }
        page.Children()?.Remove(&self.guide.visual)?;
        page.Children()?.Remove(&self.bar.layer.visual)
    }
    /// How much of the window the tools take at its lower edge.
    pub fn high(w: f32) -> f32 {
        if w < WIDE {
            2.0 * ROW + 16.0
        } else {
            ROW + 20.0
        }
    }
    /// The part of the picture that is to be seen.
    pub fn view(&self) -> Rect {
        if self.tool == Tool::Crop {
            self.sheet.all()
        } else {
            self.sheet.view()
        }
    }
    /// Something is being written, so letters are letters.
    pub fn writes(&self) -> bool {
        self.typing.is_some()
    }
    fn at(&self, x: f32, y: f32) -> At {
        ((x - self.place.0) / self.place.2, (y - self.place.1) / self.place.2)
    }
    fn seen(&self, r: Rect) -> Rect {
        let (x, y, z) = self.place;
        rect(x + r.x * z, y + r.y * z, r.w * z, r.h * z)
    }
    fn wide(&self) -> f32 {
        WIDTHS[self.width] / self.unit
    }
    fn blur(&self, m: &Mark) -> Option<Rc<Bitmap>> {
        let Shape::Hide(a, b) = m.shape else { return None };
        let full = self.full.as_ref()?;
        let r = rancor_core::snap::whole(span(a, b), self.sheet.size);
        let key = [r.x, r.y, r.w, r.h].map(|v| v as i32);
        if r.w < 1.0 || r.h < 1.0 {
            return None;
        }
        let mut all = self.blurs.borrow_mut();
        if let Some(b) = all.get(&key) {
            return Some(b.clone());
        }
        // Only a few colours are left of it, so nobody can bring back what was there.
        let k = full.w as f32 / self.sheet.size.0;
        let cell = (self.sheet.size.0.max(self.sheet.size.1) / 60.0).clamp(18.0, 90.0);
        let few = full.cut(r.scale(k)).shrink((r.w / cell).ceil() as u32, (r.h / cell).ceil() as u32);
        if all.len() > 24 {
            all.clear();
        }
        let b = Bitmap::new(few.w, few.h, few.bgra);
        all.insert(key, b.clone());
        Some(b)
    }
    /// What is being changed is painted apart from the others.
    fn lively(&self) -> Option<usize> {
        match self.grab {
            Some(Grab::Draw(i) | Grab::Shift(i, _) | Grab::Grip(i, _)) => Some(i),
            _ => self.typing,
        }
    }

    pub fn act(&mut self, sh: &Shared, d: Do) {
        match d {
            Do::Tool(t) => {
                self.finish();
                if self.tool == Tool::Crop && t != Tool::Crop {
                    self.sheet.cut(self.crop);
                }
                if t == Tool::Crop {
                    self.crop = self.sheet.view();
                }
                if t != Tool::Select {
                    self.chosen = None;
                }
                self.tool = t;
            }
            Do::Color(c) => {
                self.color = c;
                self.restyle(sh, |m| m.color = c);
            }
            Do::Width(w) => {
                self.width = w;
                let (line, size) = (WIDTHS[w] / self.unit, SIZES[w] / self.unit);
                self.restyle(sh, |m| {
                    m.width = match m.shape {
                        Shape::Text(..) => size,
                        Shape::Marker(_) => line * 5.0,
                        _ => line,
                    }
                });
            }
            Do::Undo | Do::Redo => {
                self.finish();
                self.chosen = None;
                _ = if d == Do::Undo { self.sheet.undo() } else { self.sheet.redo() };
                self.crop = self.sheet.view();
            }
        }
        (self.dirty, self.light) = (true, true);
        self.shown = None;
    }
    fn restyle(&mut self, sh: &Shared, f: impl FnOnce(&mut Mark)) {
        let Some(i) = self.typing.or(self.chosen) else { return };
        if self.typing.is_none() {
            self.sheet.note();
        }
        if let Some(m) = self.sheet.mark(i) {
            f(m);
            if let Shape::Text(_, t, s) = &mut m.shape {
                *s = measure(sh, t, m.width);
            }
        }
        if self.typing.is_none() {
            self.sheet.settle();
        }
    }
    /// The part that was being cut out is cut out now.
    pub fn finish(&mut self) {
        self.grab = None;
        if let Some(i) = self.typing.take() {
            if self.sheet.marks().get(i).is_some_and(|m| m.empty()) {
                self.sheet.take(i);
                self.chosen = None;
            }
            self.sheet.settle();
            (self.dirty, self.light) = (true, true);
        }
        self.shown = None;
    }
    /// Nothing is half done any more: this is what is to be kept.
    pub fn whole(&mut self) {
        self.finish();
        self.chosen = None;
        if self.tool == Tool::Crop {
            self.sheet.cut(self.crop);
        }
        self.dirty = true;
    }

    pub fn press(&mut self, sh: &Shared, x: f32, y: f32, twice: bool) {
        let p = self.at(x, y);
        let reach = REACH / self.place.2;
        self.finish();
        (self.dirty, self.light) = (true, true);
        if self.tool == Tool::Crop {
            self.grab = edges(self.crop, p, reach * 1.6).map(|e| Grab::Crop(e, self.crop, p));
            return;
        }
        let on = self.sheet.hit(p, reach);
        let text = |i: &usize| matches!(self.sheet.marks()[*i].shape, Shape::Text(..));
        let written = on.filter(text);
        if self.tool == Tool::Select || self.tool == Tool::Text && written.is_some() {
            let grip = self.chosen.and_then(|c| {
                let v = self.sheet.marks().get(c)?.grips();
                v.iter().position(|q| (q.0 - p.0).hypot(q.1 - p.1) <= reach * 1.4).map(|n| (c, n))
            });
            if let Some((c, n)) = grip {
                self.sheet.note();
                self.grab = Some(Grab::Grip(c, n));
                return;
            }
            self.chosen = on;
            if let Some(i) = on {
                self.sheet.note();
                if written.is_some() && (twice || self.tool == Tool::Text) {
                    self.typing = Some(i);
                } else {
                    self.grab = Some(Grab::Shift(i, p));
                }
            }
            return;
        }
        let shape = match self.tool {
            Tool::Pen => Shape::Pen(vec![p]),
            Tool::Marker => Shape::Marker(vec![p]),
            Tool::Arrow => Shape::Arrow(p, p),
            Tool::Line => Shape::Line(p, p),
            Tool::Box => Shape::Box(p, p),
            Tool::Oval => Shape::Oval(p, p),
            Tool::Hide => Shape::Hide(p, p),
            _ => {
                let size = SIZES[self.width] / self.unit;
                let s = measure(sh, "", size);
                // The pointer is in the middle of the line that is written.
                let i = self.sheet.add(Mark { shape: Shape::Text((p.0, p.1 - s.1 / 2.0), String::new(), s), color: self.color, width: size });
                (self.typing, self.chosen) = (Some(i), Some(i));
                return;
            }
        };
        let width = self.wide() * if self.tool == Tool::Marker { 5.0 } else { 1.0 };
        let i = self.sheet.add(Mark { shape, color: self.color, width });
        self.grab = Some(Grab::Draw(i));
    }
    /// The pointer moves, with the button held down.
    pub fn moved(&mut self, x: f32, y: f32, even: bool) {
        let p = self.at(x, y);
        let size = self.sheet.size;
        match &mut self.grab {
            Some(Grab::Draw(i)) => {
                if let Some(m) = self.sheet.mark(*i) {
                    m.draw(p, even);
                }
            }
            Some(Grab::Shift(i, at)) => {
                let d = (p.0 - at.0, p.1 - at.1);
                *at = p;
                if let Some(m) = self.sheet.mark(*i) {
                    m.shift(d);
                }
            }
            Some(Grab::Grip(i, n)) => {
                if let Some(m) = self.sheet.mark(*i) {
                    m.pull(*n, p, even);
                }
            }
            Some(Grab::Crop(e, was, at)) => self.crop = pulled(*was, *e, (p.0 - at.0, p.1 - at.1), size, 12.0),
            None => return,
        }
        self.light = true;
    }
    pub fn drags(&self) -> bool {
        self.grab.is_some()
    }
    pub fn release(&mut self) {
        match self.grab.take() {
            Some(Grab::Draw(i)) => {
                if self.sheet.marks().get(i).is_some_and(|m| m.empty()) {
                    self.sheet.take(i);
                }
                self.sheet.settle();
            }
            Some(Grab::Shift(..) | Grab::Grip(..)) => self.sheet.settle(),
            _ => {}
        }
        self.shown = None;
        (self.dirty, self.light) = (true, true);
    }
    fn write(&mut self, sh: &Shared, f: impl FnOnce(&mut String)) {
        if let Some(m) = self.typing.and_then(|i| self.sheet.mark(i)) {
            if let Shape::Text(_, t, s) = &mut m.shape {
                f(t);
                *s = measure(sh, t, m.width);
            }
            self.light = true;
        }
    }
    pub fn letter(&mut self, sh: &Shared, c: char) {
        if c >= ' ' && c != '\u{7f}' {
            self.write(sh, |t| t.push(c));
        }
    }
    /// Answers whether the key meant something here.
    pub fn key(&mut self, sh: &Shared, k: VIRTUAL_KEY, ctrl: bool, shift: bool, win: isize) -> bool {
        if self.typing.is_some() {
            match k {
                VK_ESCAPE => self.finish(),
                VK_RETURN if ctrl => self.finish(),
                VK_RETURN => self.write(sh, |t| t.push('\n')),
                VK_BACK if ctrl => self.write(sh, |t| {
                    let n = t.trim_end().rfind(char::is_whitespace).map_or(0, |i| i + 1);
                    t.truncate(n);
                }),
                VK_BACK => self.write(sh, |t| _ = t.pop()),
                VK_V if ctrl => {
                    if let Some(Clip::Text(s)) = clipboard::read(win) {
                        self.write(sh, |t| t.push_str(&s.replace("\r\n", "\n")));
                    }
                }
                VK_Z if ctrl => self.act(sh, Do::Undo),
                // Everything else that comes with Ctrl is meant for the window.
                _ => return !ctrl,
            }
            return true;
        }
        let step = if shift { 10.0 } else { 1.0 };
        let way = match k {
            VK_LEFT => Some((-step, 0.0)),
            VK_RIGHT => Some((step, 0.0)),
            VK_UP => Some((0.0, -step)),
            VK_DOWN => Some((0.0, step)),
            _ => None,
        };
        match k {
            VK_Z if ctrl => self.act(sh, if shift { Do::Redo } else { Do::Undo }),
            VK_Y if ctrl => self.act(sh, Do::Redo),
            VK_DELETE | VK_BACK if self.chosen.is_some() => {
                self.sheet.remove(self.chosen.take().unwrap());
                (self.dirty, self.light, self.shown) = (true, true, None);
            }
            VK_ESCAPE if self.tool == Tool::Crop => {
                self.crop = self.sheet.view();
                self.act(sh, Do::Tool(Tool::Select));
            }
            VK_RETURN if self.tool == Tool::Crop => self.act(sh, Do::Tool(Tool::Select)),
            VK_ESCAPE if self.chosen.is_some() => {
                self.chosen = None;
                self.light = true;
            }
            _ if way.is_some() && self.chosen.is_some() => {
                self.sheet.note();
                if let Some(m) = self.chosen.and_then(|i| self.sheet.mark(i)) {
                    m.shift(way.unwrap());
                }
                (self.dirty, self.light) = (true, true);
            }
            // The arrows would go to the next picture, and leave this one behind.
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_SPACE | VK_RETURN => {}
            _ => {
                let t = match k {
                    _ if ctrl => return false,
                    VK_V => Tool::Select,
                    VK_P => Tool::Pen,
                    VK_H => Tool::Marker,
                    VK_A => Tool::Arrow,
                    VK_L => Tool::Line,
                    VK_R => Tool::Box,
                    VK_O => Tool::Oval,
                    VK_T => Tool::Text,
                    VK_B => Tool::Hide,
                    VK_C => Tool::Crop,
                    _ => return false,
                };
                self.act(sh, Do::Tool(t));
            }
        }
        true
    }
    /// What the pointer should look like there: a cross, or that of text.
    pub fn pointer(&self) -> (bool, bool) {
        (!matches!(self.tool, Tool::Select | Tool::Text | Tool::Crop), self.tool == Tool::Text)
    }
    /// What the tool does, in words.
    pub fn says(&self) -> &'static str {
        match self.tool {
            Tool::Select => tr("Choose and move"),
            Tool::Pen => tr("Pen"),
            Tool::Marker => tr("Highlighter"),
            Tool::Arrow => tr("Arrow"),
            Tool::Line => tr("Line"),
            Tool::Box => tr("Rectangle"),
            Tool::Oval => tr("Oval"),
            Tool::Text => tr("Text"),
            Tool::Hide => tr("Blur something out"),
            Tool::Crop => tr("Crop"),
        }
    }

    pub fn paint(&mut self, s: &Stage, c: &Palette) -> Result<()> {
        let lively = self.lively();
        if std::mem::take(&mut self.dirty) || self.shown != lively {
            self.shown = lively;
            let (w, h) = self.sheet.size;
            self.done.paint(w, h, 1.0, |p| {
                for (i, m) in self.sheet.marks().iter().enumerate().filter(|(i, _)| Some(*i) != lively) {
                    let _ = i;
                    draw(p, m, self.blur(m));
                }
            })?;
            self.done.stretch()?;
            self.paint_bar(s, c)?;
            self.light = true;
        }
        if !std::mem::take(&mut self.light) {
            return Ok(());
        }
        let m = lively.and_then(|i| self.sheet.marks().get(i));
        self.live.visual.SetOpacity(m.is_some() as u8 as f32)?;
        if let Some(m) = m {
            // In steps, so that the paper does not have to grow with every move.
            let r = m.bounds();
            let (x, y) = (r.x.floor(), r.y.floor());
            let up = |v: f32| (v / 128.0).ceil().max(1.0) * 128.0;
            let (w, h) = (up(r.right() - x), up(r.bottom() - y));
            self.live.visual.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            self.live.paint(w, h, 1.0, |p| p.inner(rect(-x, -y, w, h), |p| draw(p, m, self.blur(m))))?;
            self.live.stretch()?;
        }
        self.paint_guide(s, c)
    }
    /// What is around the chosen one, or around the part that stays.
    fn paint_guide(&self, s: &Stage, c: &Palette) -> Result<()> {
        let chosen = self.chosen.or(self.typing).and_then(|i| self.sheet.marks().get(i));
        let crop = self.tool == Tool::Crop;
        self.guide.visual.SetOpacity((crop || chosen.is_some()) as u8 as f32)?;
        if !crop && chosen.is_none() {
            return Ok(());
        }
        self.guide.paint(s.w, s.hgt, s.scale, |p| {
            let dot = |p: &Painter, (x, y): At| {
                p.circle(x, y, 5.5, Color::BLACK.alpha(0.28));
                p.circle(x, y, 4.75, Color::WHITE);
                p.circle(x, y, 3.25, c.accent);
            };
            if crop {
                let (all, r) = (self.seen(self.sheet.all()), self.seen(self.crop));
                let dark = Color::BLACK.alpha(0.52);
                p.fill(rect(all.x, all.y, all.w, r.y - all.y), 0.0, dark);
                p.fill(rect(all.x, r.bottom(), all.w, all.bottom() - r.bottom()), 0.0, dark);
                p.fill(rect(all.x, r.y, r.x - all.x, r.h), 0.0, dark);
                p.fill(rect(r.right(), r.y, all.right() - r.right(), r.h), 0.0, dark);
                for i in [1.0, 2.0] {
                    let thin = Color::WHITE.alpha(0.28);
                    p.fill(rect(r.x + r.w * i / 3.0, r.y, 1.0, r.h), 0.0, thin);
                    p.fill(rect(r.x, r.y + r.h * i / 3.0, r.w, 1.0), 0.0, thin);
                }
                p.stroke(r.inset(-1.0, -1.0), 0.0, 1.0, Color::WHITE.alpha(0.9));
                let (long, thick) = (20f32.min(r.w / 2.0).min(r.h / 2.0), 3.5);
                for (x, y, dx, dy) in [(r.x, r.y, 1.0, 1.0), (r.right(), r.y, -1.0, 1.0), (r.x, r.bottom(), 1.0, -1.0), (r.right(), r.bottom(), -1.0, -1.0)] {
                    let (x, y) = (x - dx * thick / 2.0, y - dy * thick / 2.0);
                    p.line((x, y), (x + dx * long, y), thick, Color::WHITE);
                    p.line((x, y), (x, y + dy * long), thick, Color::WHITE);
                }
                return;
            }
            let Some(m) = chosen else { return };
            let r = self.seen(m.bounds());
            if let (true, Shape::Text(a, t, _)) = (self.typing.is_some(), &m.shape) {
                p.stroke(r.inset(-5.0, -2.0), 5.0, 1.0, c.accent.alpha(0.8));
                // The caret stands after the last letter.
                let last = t.rsplit('\n').next().unwrap_or("");
                let line = measure(p.shared(), "x", m.width).1;
                let n = t.matches('\n').count() as f32;
                let x = if last.is_empty() { 0.0 } else { p.shared().rich_size(last, m.width, 650, Some(ENDLESS), &[]).0 };
                let q = self.seen(rect(a.0 + x, a.1 + n * line, 0.0, line));
                p.fill(rect(q.x + 1.0, q.y + q.h * 0.1, 2.0, q.h * 0.8), 1.0, c.accent);
                return;
            }
            let v = m.grips();
            if v.len() != 2 {
                p.stroke(r.inset(-3.0, -3.0), 4.0, 1.5, c.accent.alpha(0.9));
            }
            for (x, y) in v {
                let q = self.seen(rect(x, y, 0.0, 0.0));
                dot(p, (q.x, q.y));
            }
        })
    }
    fn paint_bar(&mut self, s: &Stage, c: &Palette) -> Result<()> {
        let two = s.w < WIDE;
        let (t, colors, widths, back) = (TOOLS.len() as f32 * 34.0, COLORS.len() as f32 * 25.0, 3.0 * 32.0, 68.0);
        let gap = 17.0;
        let w = if two { t + gap + back + 14.0 } else { t + colors + widths + back + 3.0 * gap + 14.0 };
        let h = if two { 2.0 * ROW - 4.0 } else { ROW };
        let b = rect(((s.w - w) / 2.0).round(), s.hgt - h - 10.0, w, h);
        let (tool, color, width, can) = (self.tool, self.color, self.width, self.sheet.can());
        let c = *c;
        self.bar.paint(s, b, |p, v| {
            let q = if two { 20.0 } else { ROW / 2.0 };
            p.fill(b, q, if c.dark { rgb(0x29292d).alpha(0.97) } else { Color::WHITE.alpha(0.97) });
            p.stroke_gradient(b.inset(0.5, 0.5), q, 1.0, &[(0.0, c.text.alpha(0.2)), (1.0, c.text.alpha(0.09))], false);
            let line = |p: &Painter, x: f32, y: f32| p.fill(rect(x + gap / 2.0 - 0.5, y + 13.0, 1.0, ROW - 26.0), 0.0, c.line);
            let (mut x, mut y) = (b.x + 7.0, b.y);
            for t in TOOLS {
                let r = rect(x, y + 6.0, 34.0, 34.0);
                let on = t == tool;
                if on {
                    p.fill(r, 17.0, c.accent);
                }
                icon(p, t, r, if on { Color::WHITE } else { c.text });
                spot(v, r, if on { -1.0 } else { 17.0 }, Act::Ink(Do::Tool(t)));
                x += 34.0;
            }
            let mut undo = |p: &Painter, x: f32, y: f32| {
                for (i, (icon, on, d)) in [(g::UNDO, can.0, Do::Undo), (g::REDO, can.1, Do::Redo)].into_iter().enumerate() {
                    kit::glyph(p, &c, v, rect(x + i as f32 * 34.0, y + 6.0, 34.0, 34.0), icon, on, Act::Ink(d));
                }
            };
            if two {
                line(p, x, y);
                undo(p, x + gap, y);
                (x, y) = (b.x + (w - colors - gap - widths) / 2.0, y + ROW - 6.0);
            } else {
                line(p, x, y);
                undo(p, b.right() - 7.0 - back, y);
                x += gap;
            }
            for (i, hex) in COLORS.into_iter().enumerate() {
                let r = rect(x, y + 6.0, 25.0, 34.0);
                let (cx, cy) = (r.cx(), r.cy());
                if i == color {
                    p.ring(cx, cy, 10.0, 2.0, 0.0, c.accent, c.accent);
                }
                p.circle(cx, cy, 7.0, rgb(hex));
                p.oval(rect(cx - 7.0, cy - 7.0, 14.0, 14.0), 1.0, c.text.alpha(0.2));
                spot(v, r, -1.0, Act::Ink(Do::Color(i)));
                x += 25.0;
            }
            line(p, x, y);
            x += gap;
            for (i, wide) in WIDTHS.into_iter().enumerate() {
                let r = rect(x, y + 7.0, 32.0, 32.0);
                if i == width {
                    p.fill(r, 16.0, c.text.alpha(0.13));
                }
                p.line((r.cx() - 7.0, r.cy()), (r.cx() + 7.0, r.cy()), wide * 0.8, c.text);
                spot(v, r, if i == width { -1.0 } else { 16.0 }, Act::Ink(Do::Width(i)));
                x += 32.0;
            }
            if !two {
                line(p, x, y);
            }
        })
    }

    /// The picture with everything that was drawn, as large as the file has it.
    pub fn result(&self, gfx: &Gfx) -> Result<Option<Pixels>> {
        let Some(full) = &self.full else { return Ok(None) };
        let k = full.w as f32 / self.sheet.size.0;
        let r = self.sheet.view();
        let px = rancor_core::snap::whole(r.scale(k), (full.w as f32, full.h as f32));
        let (w, h) = (px.w.max(1.0) as u32, px.h.max(1.0) as u32);
        // Only the part that stays goes to the painter: a photo can be larger than it takes.
        let part = full.cut(px);
        let b = Bitmap::new(part.w, part.h, part.bgra);
        let bgra = gfx.offscreen(w, h, k, |p| {
            p.image(&b, p.area(), 0.0, 1.0);
            p.inner(rect(-px.x / k, -px.y / k, self.sheet.size.0, self.sheet.size.1), |p| {
                for m in self.sheet.marks() {
                    draw(p, m, self.blur(m));
                }
            });
        })?;
        Ok(Some(Pixels { w, h, bgra }))
    }
}

fn icon(p: &Painter, t: Tool, r: Rect, c: Color) {
    let (x, y) = (r.cx(), r.cy());
    let w = 1.7;
    match t {
        Tool::Select => p.shape(&[(x - 4.0, y - 7.0), (x + 6.5, y + 3.2), (x + 1.2, y + 3.8), (x - 4.0, y + 8.0)], 1.0, &[(0.0, c), (1.0, c)], (0.0, c)),
        Tool::Pen => p.icon('\u{E70F}', r, 15.0, c),
        Tool::Marker => p.icon('\u{E7E6}', r, 15.0, c),
        Tool::Arrow => {
            p.line((x - 6.0, y + 6.0), (x + 5.5, y - 5.5), w, c);
            p.line((x - 1.5, y - 6.0), (x + 6.0, y - 6.0), w, c);
            p.line((x + 6.0, y - 6.0), (x + 6.0, y + 1.5), w, c);
        }
        Tool::Line => p.line((x - 6.0, y + 6.0), (x + 6.0, y - 6.0), w, c),
        Tool::Box => p.stroke(rect(x - 7.5, y - 6.0, 15.0, 12.0), 2.5, w, c),
        Tool::Oval => p.oval(rect(x - 7.5, y - 7.5, 15.0, 15.0), w, c),
        Tool::Text => p.icon(g::TEXT, r, 15.0, c),
        Tool::Hide => {
            // Squares that get fainter: what is left of writing.
            for i in 0..9 {
                let (a, b) = ((i % 3) as f32, (i / 3) as f32);
                p.fill(rect(x - 7.5 + a * 5.3, y - 7.5 + b * 5.3, 4.4, 4.4), 1.0, c.alpha([1.0, 0.45, 0.8, 0.35, 0.9, 0.5, 0.7, 0.4, 1.0][i]));
            }
        }
        Tool::Crop => p.icon('\u{E7A8}', r, 15.0, c),
    }
}
