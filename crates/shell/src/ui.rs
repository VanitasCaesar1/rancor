//! The controls. A view is a function that draws itself and says what can be clicked;
//! anything that has to move is declared here and carried out by the compositor.
use crate::state::*;
use crate::views::mac::Pic;
use rancor_compose::{Align, Bitmap, Painter, TextStyle};
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::{rect, Rect};
use std::rc::Rc;

pub mod g {
    //! Glyphs of Segoe Fluent Icons.
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const WIFI: [char; 5] = ['\u{EB5E}', '\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'];
    pub const ETHERNET: char = '\u{E839}';
    pub const OFFLINE: char = '\u{F384}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const MUTE: char = '\u{E74F}';
    pub const POWER: char = '\u{E7E8}';
    pub const LOCK: char = '\u{E72E}';
    pub const UP: char = '\u{E70E}';
    pub const LAPTOP: char = '\u{E7F8}';
    pub const WEATHER: char = '\u{E706}';
    pub const MOON: char = '\u{E708}';
    pub const RESTART: char = '\u{E777}';
    pub const SIGN_OUT: char = '\u{F3B1}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const NEXT: char = '\u{F8AD}';
    pub const PREV: char = '\u{F8AC}';
    pub const BELL: char = '\u{EA8F}';
    pub const CALENDAR: char = '\u{E787}';
    /// The key.
    pub const ENTER: char = '\u{E751}';
    pub const NEW_WINDOW: char = '\u{E737}';
    pub const ADD: char = '\u{E710}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DELETE: char = '\u{E74D}';
    pub const PIN: char = '\u{E718}';
    pub const UNPIN: char = '\u{E77A}';
    pub const CLOSE: char = '\u{E711}';
    pub const CHECK: char = '\u{E73E}';
    pub const RIGHT: char = '\u{E76C}';
    pub const LEFT: char = '\u{E76B}';
    pub const DOWN: char = '\u{E70D}';
    pub const BACK: char = '\u{E72B}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8A5}';
    pub const GLOBE: char = '\u{E774}';
    pub const CALC: char = '\u{E8EF}';
    pub const COPY: char = '\u{E8C8}';
    pub const PASTE: char = '\u{E77F}';
    pub const CAMERA: char = '\u{E722}';
    pub const MIC: char = '\u{E720}';
    pub const CAPS: char = '\u{E752}';
    /// Drawn by hand where it is shown.
    pub const ISLAND: char = '\u{E000}';
    pub const SUN: char = '\u{E706}';
    pub const NIGHT: char = '\u{F08C}';
    pub const TIMER: char = '\u{E916}';
    pub const CLOCK: char = '\u{E823}';
    pub const CPU: char = '\u{E950}';
    pub const MEMORY: char = '\u{EEA0}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const HEADPHONES: char = '\u{E7F6}';
    pub const SPEAKER: char = '\u{E7F5}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const REFRESH: char = '\u{E72C}';
    pub const PERSON: char = '\u{E77B}';
    pub const BRUSH: char = '\u{E771}';
    pub const APPS: char = '\u{E71D}';
    pub const INFO: char = '\u{E946}';
    pub const LINK: char = '\u{E71B}';
    pub const SHIELD: char = '\u{EA18}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const TEXT: char = '\u{E8D2}';
    pub const MORE: char = '\u{E712}';
    pub const LEAF: char = '\u{EC0A}';
    pub const SPEED: char = '\u{EC4A}';
    pub const CODE: char = '\u{E943}';
    pub const HOME: char = '\u{E80F}';
    pub const PHONE: char = '\u{E8EA}';
    pub const CALL: char = '\u{E717}';
    pub const SEND: char = '\u{E724}';
    pub const CHAT: char = '\u{E8BD}';
    pub const HOUSE: char = '\u{EA8A}';
    pub const LENS: char = '\u{E8B8}';
    pub const GEAR: char = '\u{F8B0}';
    pub const HIDE: char = '\u{ED1A}';
    pub const WINDOW: char = '\u{E8A7}';
    pub const FOCUS: char = '\u{F272}';
    pub const TODO: char = '\u{E9D5}';
    pub const STASH: char = '\u{F0E3}';
    pub const BOLT: char = '\u{E945}';
    pub const SCREEN: char = '\u{E7F4}';
    pub const PLACE: char = '\u{E707}';
    pub const CAST: char = '\u{EC15}';
    pub const PICKER: char = '\u{EF3C}';
    pub const ACCESS: char = '\u{E776}';
    pub const EDIT: char = '\u{E70F}';
    pub const KEY: char = '\u{E8D7}';
    pub const STOP: char = '\u{E71A}';
    pub const MOUSE: char = '\u{E962}';
    pub const UNDO: char = '\u{E7A7}';
    pub const REDO: char = '\u{E7A6}';
    pub const CUT: char = '\u{E8C6}';
    pub const ALL: char = '\u{E8B3}';
    pub const SAVE: char = '\u{E74E}';
    pub const OPEN: char = '\u{E8E5}';
    pub const PRINT: char = '\u{E749}';
    pub const LARGER: char = '\u{E8A3}';
    pub const SMALLER: char = '\u{E71F}';
    pub const FULL: char = '\u{E740}';
    pub const SMILE: char = '\u{E76E}';
    pub const MINIMIZE: char = '\u{E921}';
    pub const MAXIMIZE: char = '\u{E922}';
    pub const HALF: [char; 2] = ['\u{E90C}', '\u{E90D}'];
    pub const MUSIC: char = '\u{E8D6}';
    pub const VIDEO: char = '\u{E714}';
    pub const MIDDLE: char = '\u{E73F}';
    pub const BATTERY: [char; 11] = ['\u{E850}', '\u{E851}', '\u{E852}', '\u{E853}', '\u{E854}', '\u{E855}', '\u{E856}', '\u{E857}', '\u{E858}', '\u{E859}', '\u{E83F}'];
    pub const CHARGING: [char; 11] = ['\u{E85A}', '\u{E85B}', '\u{E85C}', '\u{E85D}', '\u{E85E}', '\u{E85F}', '\u{E860}', '\u{E861}', '\u{E862}', '\u{E83E}', '\u{EA93}'];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Toggle(bool),
    Radio(bool),
    Slider,
    Field,
}

#[derive(Clone)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Right click.
    pub alt: Act,
    /// For screen readers.
    pub label: String,
    /// What it shows at the moment, also for them; may change while the button is held.
    pub detail: String,
    pub role: Role,
    /// Corner radius of the hover highlight; `None`: no highlight.
    pub glow: Option<f32>,
    /// A slider's value.
    pub value: f32,
    /// Shown in a bubble while hovering.
    pub tip: Option<String>,
    /// Can be dragged along the bar.
    pub drag: Option<String>,
    /// Something of the stash that can be dragged into other programs.
    pub take: Option<u64>,
    /// A file that can be dragged into other programs.
    pub file: Option<String>,
    /// The sprite that gives way when this is pressed.
    pub pic: Option<String>,
    /// It lies askew: its box before it was turned, around which point, and how far.
    pub askew: Option<(Rect, (f32, f32), f32)>,
}
impl Spot {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.r.contains(x, y)
            && self.askew.is_none_or(|(r, (cx, cy), a)| {
                let ((s, c), (dx, dy)) = (a.sin_cos(), (x - cx, y - cy));
                r.contains(cx + dx * c + dy * s, cy - dx * s + dy * c)
            })
    }
}

/// A picture that keeps its identity between redraws, so it can glide to its new place.
#[derive(Clone)]
pub struct Sprite {
    pub key: String,
    pub r: Rect,
    pub draw: Drawn,
    /// Grows when the pointer comes near.
    pub magnify: bool,
}
#[derive(Clone)]
pub enum Drawn {
    Icon(Rc<Bitmap>, f32),
    /// Name to take a letter from while there is no icon.
    Letter(String),
    Dot(Color),
    /// The mark of Start.
    Mark,
    /// An icon of the dock, on its tile.
    Dock {
        pic: Pic,
        clear: bool,
        badge: u32,
    },
    /// One of the things that come out of a folder in the dock.
    Fan {
        pic: Option<(Option<Rc<Bitmap>>, bool)>,
        label: String,
        dark: bool,
        /// How far it is turned, and the middle of its picture, around which that happens.
        lean: f32,
        middle: (f32, f32),
        /// Width of the pill with the name.
        wide: f32,
        /// It is a folder, as clear glass or in colour.
        folder: Option<bool>,
    },
    /// The point of a name, towards the icon it belongs to.
    Tail(Color, Color, rancor_core::config::Edge),
}
impl PartialEq for Drawn {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Drawn::Icon(a, x), Drawn::Icon(b, y)) => Rc::ptr_eq(a, b) && x == y,
            (Drawn::Letter(a), Drawn::Letter(b)) => a == b,
            (Drawn::Dot(a), Drawn::Dot(b)) => a == b,
            (Drawn::Mark, Drawn::Mark) => true,
            (Drawn::Tail(a, b, c), Drawn::Tail(x, y, z)) => a == x && b == y && c == z,
            (Drawn::Fan { pic: a, label: s, dark: x, lean: l, folder: f, .. }, Drawn::Fan { pic: b, label: t, dark: y, lean: m, folder: g, .. }) => {
                let which = |p: &Option<(Option<Rc<Bitmap>>, bool)>| p.as_ref().map(|p| p.0.as_ref().map(Rc::as_ptr));
                s == t && x == y && l == m && f == g && which(a) == which(b)
            }
            (Drawn::Dock { pic: a, clear: x, badge: n }, Drawn::Dock { pic: b, clear: y, badge: m }) => a == b && x == y && n == m,
            _ => false,
        }
    }
}

/// A small control whose parts glide when it changes: a switch, the knob of a slider, what is chosen of a few.
#[derive(Clone, PartialEq)]
pub struct Mover {
    pub key: String,
    pub r: Rect,
    /// Where, how round and in which colour.
    pub boxes: Vec<(Rect, f32, Color)>,
    /// Words that ride along.
    pub label: Option<(Rect, String, TextStyle)>,
    /// A finger is on it, so it follows at once.
    pub held: bool,
    /// New words push the old ones up and out.
    pub rolls: bool,
}
impl Mover {
    pub fn paint(&self, p: &Painter) {
        for (r, q, c) in &self.boxes {
            p.fill(*r, *q, *c);
        }
        if let Some((r, s, t)) = &self.label {
            p.text(s, *r, *t);
        }
    }
}

/// Everything a view declares besides what it paints.
#[derive(Default, Clone)]
pub struct Out {
    pub spots: Vec<Spot>,
    /// Where the scrolled part goes and how tall it is.
    pub body: Option<(Rect, f32)>,
    /// What the scrolled part is, if it is read from its end.
    pub tail: Option<String>,
    pub caret: Option<Rect>,
    /// The selection frame; it glides between places.
    pub ring: Option<(Rect, f32)>,
    /// The chosen row of a list: a lighter field under the text, which glides as well.
    pub choice: Option<(Rect, f32)>,
    pub sprites: Vec<Sprite>,
    pub movers: Vec<Mover>,
    pub wave: Option<(Rect, Color)>,
    /// Where the picture of the camera goes, and how round it is.
    pub mirror: Option<(Rect, f32)>,
    pub thumbs: Vec<(isize, Rect)>,
    /// Minimised windows in the dock, where their pictures go, and the icon in the corner.
    pub minis: Vec<(isize, Rect, Option<Rc<Bitmap>>)>,
    /// Text too long for its place: it scrolls by.
    pub marquee: Option<(Rect, String, TextStyle)>,
    /// Text fields: where the text starts, how wide it is, its size.
    pub edits: Vec<(Field, Rect, f32)>,
}

pub struct Ui<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub st: &'a State,
    pub c: Palette,
    pub out: Out,
    pub ctx: Ctx,
}

/// What depends on the screen the view is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ctx {
    /// How many app buttons fit in the bar.
    pub apps: usize,
    pub monitor: isize,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
    Quiet,
}

impl<'a, 'p> Ui<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx) -> Self {
        Ui { p, st, c: st.pal, out: Out::default(), ctx }
    }
    /// In the colours of what is being drawn.
    pub fn of(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx, w: &What) -> Self {
        Ui { c: st.pal_of(w), ..Self::new(p, st, ctx) }
    }
    pub fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
        TextStyle { size, weight, align, color, wrap: false }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Left));
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Center));
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Right));
    }
    /// Wrapped text. Returns its height.
    pub fn para(&self, s: &str, r: Rect, size: f32, color: Color) -> f32 {
        let h = self.p.shared().measure(s, size, 400, Some(r.w)).1;
        self.p.text(s, rect(r.x, r.y, r.w, h.min(r.h) + 1.0), TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
        h
    }
    pub fn card(&self, r: Rect) {
        self.pane(r, 18.0, self.c.card);
    }
    /// A thin piece of glass on the glass: a fill with light along its edge.
    pub fn pane(&self, r: Rect, radius: f32, col: Color) {
        self.p.fill(r, radius, col);
        let w = |a: f32| Color::WHITE.alpha(if self.c.dark { a } else { a * 3.2 });
        self.p.stroke_gradient(r, radius, 1.0, &[(0.0, w(0.20)), (0.35, w(0.06)), (0.7, w(0.03)), (1.0, w(0.11))], true);
    }
    /// Make an area clickable.
    pub fn spot(&mut self, r: Rect, label: &str, glow: f32, act: Act) -> &mut Spot {
        self.out.spots.push(Spot {
            r,
            act,
            alt: Act::None,
            label: label.into(),
            detail: String::new(),
            role: Role::Button,
            glow: Some(glow),
            value: 0.0,
            tip: None,
            drag: None,
            take: None,
            file: None,
            pic: None,
            askew: None,
        });
        self.out.spots.last_mut().unwrap()
    }
    pub fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: Act) -> &mut Spot {
        self.p.icon(glyph, r, 15.0, self.c.dim);
        self.spot(r, label, r.h / 2.0, act)
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: Act) -> &mut Spot {
        let (bg, fg) = match kind {
            Kind::Primary => (self.c.accent, self.c.on_accent),
            Kind::Normal => (self.c.track, self.c.text),
            Kind::Quiet => (Color::BLACK.alpha(0.0), self.c.dim),
        };
        let q = r.h / 2.0;
        if kind == Kind::Quiet {
            self.p.fill(r, q, bg);
        } else {
            self.pane(r, q, bg);
        }
        match glyph {
            Some(gl) if label.is_empty() => self.p.icon(gl, r, 14.0, fg),
            Some(gl) => {
                let w = self.p.measure(label, 13.0, 600) + 22.0;
                let mut row = r.center(w.min(r.w - 12.0), r.h);
                self.p.icon(gl, row.cut_left(16.0), 14.0, fg);
                row.cut_left(6.0);
                self.text(label, row, 13.0, 600, fg);
            }
            None => self.center(label, r.inset(8.0, 0.0), 13.0, 600, fg),
        }
        self.spot(r, label, q, act)
    }
    pub fn toggle(&mut self, r: Rect, on: bool, label: &str, act: Act) {
        let t = rect(r.right() - 46.0, r.cy() - 12.0, 46.0, 24.0);
        // A wide knob, like a drop pulled towards the side it is on.
        let (w, h) = (28.0, 20.0);
        let k = rect(if on { t.right() - w - 2.0 } else { t.x + 2.0 }, t.y + 2.0, w, h);
        let boxes = vec![
            (t, 12.0, if on { self.c.accent } else { self.c.track }),
            (k.offset(0.0, 1.0), h / 2.0, Color::BLACK.alpha(0.16)),
            (k, h / 2.0, if on || !self.c.dark { Color::WHITE } else { rgb(0xd9d9de) }),
        ];
        self.mover(label, t, boxes, None, false);
        let s = self.spot(r, label, 12.0, act);
        s.role = Role::Toggle(on);
        s.glow = None;
    }
    fn mover(&mut self, name: &str, r: Rect, boxes: Vec<(Rect, f32, Color)>, label: Option<(Rect, String, TextStyle)>, held: bool) {
        // Two with the same name are told apart by their order.
        let n = self.out.movers.iter().filter(|m| m.key.trim_end_matches('\'') == name).count();
        let key = format!("{name}{}", "'".repeat(n));
        self.out.movers.push(Mover { key, r, boxes, label, held, rolls: false });
    }
    /// A line of text that rolls on to the next one when it changes.
    pub fn words(&mut self, name: &str, r: Rect, s: &str, style: TextStyle) {
        self.mover(name, r, vec![], Some((r, s.into(), style)), false);
        self.out.movers.last_mut().unwrap().rolls = true;
    }
    /// A thin line with a knob, for a value among others. `r` is 28 high.
    pub fn knob(&mut self, r: Rect, value: f32, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        let k = rect(r.x + (r.w - r.h) * v, r.cy() - 9.0, r.h, 18.0);
        let line = rect(r.x + 2.0, r.cy() - 3.0, r.w - 4.0, 6.0);
        let boxes = vec![
            (line, 3.0, self.c.track),
            (rect(line.x, line.y, (k.cx() - line.x).max(6.0), line.h), 3.0, self.c.accent),
            (k.offset(0.0, 1.0), 9.0, Color::BLACK.alpha(0.18)),
            (k, 9.0, Color::WHITE),
        ];
        let held = self.st.sliding.as_ref() == Some(&slide);
        self.mover(label, r, boxes, None, held);
        let s = self.spot(r, label, 14.0, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    /// What is chosen of many, with the two arrows that say a menu opens.
    pub fn popup(&mut self, r: Rect, value: &str, items: Rc<Vec<(String, bool, Act)>>) -> &mut Spot {
        let c = self.c;
        let mut q = r.inset(10.0, 0.0);
        let a = q.cut_right(9.0);
        q.cut_right(7.0);
        self.right(value, q, 13.0, 400, c.text);
        for up in [-1.0, 1.0] {
            let y = a.cy() + up * 2.6;
            self.p.line((a.x + 1.0, y), (a.cx(), y + up * 3.2), 1.4, c.dim);
            self.p.line((a.cx(), y + up * 3.2), (a.right() - 1.0, y), 1.4, c.dim);
        }
        let s = self.spot(r, value, 9.0, Act::Choose(items));
        s.r = r;
        s
    }
    /// A thick slider with an icon inside.
    pub fn slider(&mut self, r: Rect, value: f32, glyph: Option<char>, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        let q = r.h / 2.0;
        self.pane(r, q, self.c.track);
        let fill = rect(r.x, r.y, (r.h + (r.w - r.h) * v).max(r.h), r.h);
        // White reads as light on dark glass; on light glass it would be lost.
        let (col, ink) = if self.c.dark { (Color::WHITE.alpha(0.92), self.c.accent.mix(Color::BLACK, 0.45)) } else { (self.c.accent, self.c.on_accent) };
        self.p.fill(fill, q, col);
        if let Some(gl) = glyph {
            self.p.icon(gl, rect(r.x, r.y, r.h, r.h), (r.h * 0.44).min(17.0), ink);
        }
        let s = self.spot(r, label, q, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    pub fn segments(&mut self, r: Rect, items: &[(String, bool, Act)]) {
        let q = r.h / 2.0;
        self.p.fill(r, q, self.c.well);
        let cells = r.inset(3.0, 3.0).columns(items.len(), 3.0);
        let name = items.iter().fold(String::new(), |a, i| a + &i.0 + "/");
        for ((label, on, act), cell) in items.iter().zip(cells) {
            let place = cell.inset(4.0, 0.0);
            if *on {
                let boxes = vec![(cell.offset(0.0, 1.0), q - 3.0, Color::BLACK.alpha(if self.c.dark { 0.10 } else { 0.08 })), (cell, q - 3.0, self.c.raised)];
                self.mover(&name, r, boxes, Some((place, label.clone(), Self::style(12.5, 600, self.c.text, Align::Center))), false);
            } else {
                self.center(label, place, 12.5, 400, self.c.dim);
            }
            let s = self.spot(cell, label, q - 3.0, act.clone());
            s.role = Role::Radio(*on);
            if *on {
                s.glow = None;
            }
        }
    }
    pub fn field(&mut self, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32) {
        let on = self.st.field == Some(f);
        self.p.fill(r, (r.h / 2.0).min(14.0), if on { self.c.raised } else { self.c.well });
        let mut a = r.inset(14.0, 0.0);
        if let Some(gl) = glyph {
            self.p.icon(gl, a.cut_left(18.0), 15.0, self.c.dim);
            a.cut_left(8.0);
        }
        let s = self.spot(r, placeholder, 14.0, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        self.edit(a, f, placeholder, size);
    }
    /// The text of a field, its selection and caret.
    pub fn edit(&mut self, a: Rect, f: Field, placeholder: &str, size: f32) {
        let empty = Default::default();
        let t = self.st.drafts.get(&f).unwrap_or(&empty);
        let on = self.st.field == Some(f);
        let secret = f == Field::WifiPassword;
        let mask = |s: String| if secret { "•".repeat(s.chars().count()) } else { s };
        let shown = mask(t.text.clone());
        if shown.is_empty() {
            self.text(placeholder, a, size, 400, self.c.faint);
        }
        let x = |at: usize| self.p.measure(&mask(t.before(at)), size, 400);
        let caret = x(t.caret);
        let marked = t.selection();
        let marked = (marked.0 != marked.1).then(|| (x(marked.0), x(marked.1)));
        // Keep the caret in view.
        let shift = (caret - a.w + 4.0).max(0.0);
        self.out.edits.push((f, rect(a.x - shift, a.y, a.w + shift, a.h), size));
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked.filter(|_| on) {
            self.p.fill(rect(a.x + l - shift, a.cy() - size * 0.75, r - l, size * 1.5), 4.0, self.c.accent.alpha(0.35));
        }
        if !shown.is_empty() {
            self.text(&shown, rect(a.x - shift, a.y, a.w + shift + 1000.0, a.h), size, 400, self.c.text);
        }
        self.p.unclip();
        if on {
            self.out.caret = Some(rect(a.x + caret - shift, a.cy() - size * 0.7, 1.6, size * 1.4));
        }
    }
    /// Draw an app or file picture, or its first letter until it arrives.
    pub fn picture(&self, i: &IconRef, r: Rect) {
        // Out of sight there is no need to load anything either.
        if !self.p.sees(r) {
            return;
        }
        match i {
            IconRef::Glyph(gl) => self.p.icon(*gl, r, r.h * 0.56, self.c.text),
            IconRef::App(k) | IconRef::File(k) => match self.st.icon(k) {
                Some(b) => self.p.image_fit(&b, r, 1.0),
                None => letter(self.p, &self.c, &self.st.app_name(k), r),
            },
        }
    }
    /// Who a notification is from: their picture with the app in the corner, or just the app.
    pub fn sender(&self, n: &rancor_platform::notify::Note, r: Rect) {
        let app = if n.aumid.is_empty() { IconRef::Glyph(g::BELL) } else { IconRef::App(self.st.sender(n)) };
        match n.face.as_ref().filter(|_| self.p.sees(r)).and_then(|f| Some((self.st.icon(&format!("{}{}", crate::icons::FACE, f.path))?, f.round))) {
            Some((b, round)) => {
                self.p.image(&b, r, if round { r.h / 2.0 } else { r.h * 0.26 }, 1.0);
                if !n.aumid.is_empty() {
                    let s = (r.h * 0.5).round();
                    self.picture(&app, rect(r.right() - s + 3.0, r.bottom() - s + 3.0, s, s));
                }
            }
            None => self.picture(&app, r),
        }
    }
    pub fn empty(&self, r: Rect, glyph: char, title: &str, sub: &str) {
        let a = r.center(r.w - 40.0, 78.0);
        self.p.icon(glyph, rect(a.x, a.y, a.w, 26.0), 22.0, self.c.faint);
        self.center(title, rect(a.x, a.y + 32.0, a.w, 20.0), 13.0, 600, self.c.dim);
        self.center(sub, rect(a.x, a.y + 52.0, a.w, 18.0), 12.0, 400, self.c.faint);
    }
}

pub fn letter(p: &Painter, c: &Palette, name: &str, r: Rect) {
    p.fill(r, r.h * 0.26, c.track);
    let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
    p.text(&l, r, Ui::style(r.h * 0.5, 600, c.dim, Align::Center));
}

pub fn draw_sprite(p: &Painter, c: &Palette, d: &Drawn, r: Rect) {
    match d {
        Drawn::Icon(b, o) => p.image_fit(b, r, *o),
        Drawn::Letter(n) => letter(p, c, n, r),
        Drawn::Dot(col) => p.fill(r, r.h / 2.0, *col),
        Drawn::Mark => mark(p, c, r.center(r.w * 0.8, r.h * 0.8)),
        Drawn::Fan { pic, label, dark, lean, middle, wide, folder } => {
            let middle = (r.x + middle.0, r.y + middle.1);
            p.turned(*lean, middle, |p| crate::views::stack::blade(p, middle, *wide, pic.as_ref(), *folder, label, *dark))
        }
        Drawn::Tail(fill, line, to) => crate::views::mac::tail(p, r, *fill, *line, *to),
        Drawn::Dock { pic, clear, badge } => crate::views::mac::draw_pic(p, c, pic, *clear, *badge, r),
    }
}
/// The mark of the program: three slashes, the middle one longest.
pub fn mark(p: &Painter, c: &Palette, r: Rect) {
    let w = r.h * 0.17;
    for (i, (len, col)) in [(0.62, c.accent), (0.96, c.accent.mix(c.text, 0.6)), (0.62, c.accent)].into_iter().enumerate() {
        let x = r.cx() + (i as f32 - 1.0) * r.w * 0.30;
        let (dx, dy) = (r.w * 0.15 * len, (r.h * len - w) / 2.0);
        p.line((x + dx, r.cy() - dy), (x - dx, r.cy() + dy), w, col);
    }
}

/// `1,5 GB` style, short.
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = match n {
        n if n >= 1e12 => (n / 1099511627776.0, "TB"),
        n if n >= 1e9 => (n / 1073741824.0, "GB"),
        n if n >= 1e6 => (n / 1048576.0, "MB"),
        _ => (n / 1024.0, "KB"),
    };
    let s = if v >= 100.0 || u == "KB" { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {u}", if rancor_core::i18n::polish() { s.replace('.', ",") } else { s })
}
