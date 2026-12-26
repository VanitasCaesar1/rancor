//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use rancor_core::color::{rgb, Color, TINT};
use rancor_core::config::*;
use rancor_core::date::minutes;
use rancor_core::i18n::{plural, tr};
use rancor_core::release::Version;
use rancor_core::usage::seats;
use rancor_core::{rect, Rect};
use rancor_platform::system::Do;
use std::rc::Rc;

pub const W: f32 = 920.0;
pub const H: f32 = 730.0;
const NAV: f32 = 222.0;

/// The colour of the tile of a page.
fn tint(p: Page) -> Color {
    rgb(match p {
        Page::Wifi | Page::Bluetooth | Page::Display | Page::Input => 0x0a84ff,
        Page::Sound | Page::Alerts => 0xff375f,
        Page::Wallpaper | Page::Feeds => 0x32ade6,
        Page::Lock => 0x5856d6,
        Page::Phone => 0x30d158,
        Page::Power => 0x30d158,
        Page::Storage | Page::General | Page::Computer | Page::About | Page::Keys => 0x8e8e93,
        Page::Startup => 0xff9f0a,
        Page::Opens => 0x5e5ce6,
        Page::Tidy => 0x34c759,
        Page::Look => 0x5e5ce6,
        Page::Tiles => 0x30b0c7,
        Page::Desktop => 0x34c759,
        Page::Bar | Page::Home | Page::Island => 0x3a3a3c,
        Page::Search => 0x64748b,
        Page::Ai => 0xbf5af2,
        Page::Privacy => 0x0a84ff,
    })
}
fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::Wifi => (g::WIFI[4], "Wi-Fi"),
        Page::Bluetooth => (g::BLUETOOTH, "Bluetooth"),
        Page::Sound => (g::SPEAKER, tr("Sound")),
        Page::Display => (g::SUN, tr("Screens")),
        Page::Wallpaper => (g::PICTURE, tr("Wallpaper")),
        Page::Lock => (g::LOCK, tr("Lock screen")),
        Page::Power => (g::BATTERY[8], tr("Battery and power")),
        Page::Storage => (g::DISK, tr("Storage")),
        Page::Startup => (g::OPEN, tr("Start with Windows")),
        Page::Opens => (g::FILE, tr("Default apps")),
        Page::Tidy => (g::LEAF, tr("Clean-up")),
        Page::Input => (g::MOUSE, tr("Mouse and keyboard")),
        Page::Computer => (g::SCREEN, tr("This computer")),
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Tiles => (g::HALF[0], tr("Window layout")),
        Page::Desktop => (g::SCREEN, tr("Desktop")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Island => (g::ISLAND, tr("Island")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Phone => (g::PHONE, "iPhone"),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::BOLT, tr("AI limits")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(rancor_core::APP, top, 15.0, 600, c.text);
    ui.field(nav.cut_top(32.0), Field::Settings, tr("Search"), Some(g::SEARCH), 12.5);
    nav.cut_top(8.0);
    let wanted = ui.st.draft(Field::Settings).trim().to_lowercase();
    if wanted.is_empty() {
        const APART: f32 = 11.0;
        let high = ((nav.h - APART) / Page::ALL.len() as f32).min(32.0);
        for x in Page::ALL {
            if x == Page::General {
                let r = nav.cut_top(APART);
                ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            }
            let r = nav.cut_top(high).inset(0.0, 0.5);
            let on = x == p;
            let (gl, name) = page(x);
            if on {
                ui.out.choice = Some((r, 9.0));
            }
            ui.spot(r, name, 9.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
            let mut q = r.inset(8.0, 0.0);
            tile(ui, q.cut_left(20.0).center(20.0, 20.0), if x == Page::Wifi { super::system::net(ui.st) } else { gl }, tint(x));
            q.cut_left(9.0);
            ui.text(name, q, 12.5, if on { 600 } else { 400 }, c.text);
            if x == Page::About && ui.st.update.newer().is_some() {
                ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
            }
        }
    } else {
        let found = find(ui, &wanted);
        if found.is_empty() {
            ui.center(tr("Nothing found"), nav.cut_top(60.0), 12.5, 400, c.faint);
        }
        for (x, what) in found {
            if nav.h < 40.0 {
                break;
            }
            let r = nav.cut_top(42.0).inset(0.0, 1.0);
            let (gl, name) = page(x);
            ui.spot(r, &format!("{what}, {name}"), 9.0, Act::Open(What::Settings(x)));
            let mut q = r.inset(8.0, 0.0);
            tile(ui, q.cut_left(20.0).center(20.0, 20.0), gl, tint(x));
            q.cut_left(9.0);
            if what.is_empty() {
                ui.text(name, q, 12.5, 400, c.text);
            } else {
                ui.text(&what, rect(q.x, q.y + 4.0, q.w, 17.0), 12.5, 400, c.text);
                ui.text(name, rect(q.x, q.y + 20.0, q.w, 15.0), 11.0, 400, c.faint);
            }
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    let (trail, at) = &ui.st.trail;
    let (back, on) = (*at > 0, at + 1 < trail.len());
    let pair = head.cut_left(68.0).center(68.0, 32.0);
    ui.p.fill(pair, 16.0, c.card);
    ui.p.fill(rect(pair.cx() - 0.5, pair.y + 9.0, 1.0, 14.0), 0.0, c.line);
    for (r, glyph, name, can, act) in [(rect(pair.x, pair.y, 34.0, 32.0), g::LEFT, tr("Back"), back, false), (rect(pair.cx(), pair.y, 34.0, 32.0), g::RIGHT, tr("Forward"), on, true)] {
        ui.p.icon(glyph, r, 12.0, if can { c.text } else { c.faint.alpha(c.faint.a * 0.5) });
        if can {
            ui.spot(r.inset(2.0, 2.0), name, 14.0, Act::Leaf(act));
        }
    }
    head.cut_left(14.0);
    ui.text(page(p).1, head, 17.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = List::measure(ui, a.w, p).0;
    ui.out.body = Some((a, h + 12.0));
}
/// A glyph on a small coloured tile.
fn tile(ui: &Ui, r: Rect, glyph: char, col: Color) {
    ui.p.fill_gradient(r, r.h * 0.27, &[(0.0, col.mix(Color::WHITE, 0.16)), (1.0, col.mix(Color::BLACK, 0.06))], false);
    if glyph == g::ISLAND {
        // Nothing in the font looks like it.
        let b = r.center(r.h * 0.62, r.h * 0.26);
        return ui.p.fill(b, b.h / 2.0, Color::WHITE);
    }
    ui.p.icon(glyph, r, r.h * 0.6, Color::WHITE);
}

/// Pages and settings with these letters in their names.
pub fn find(ui: &mut Ui, wanted: &str) -> Vec<(Page, String)> {
    let mut out: Vec<(Page, String)> = Page::ALL.into_iter().filter(|p| page(*p).1.to_lowercase().contains(wanted)).map(|p| (p, String::new())).collect();
    for p in Page::ALL {
        let mut l = List::new(ui, rect(0.0, 0.0, 600.0, 1e5), true, Some(vec![]));
        rows(&mut l, p);
        out.extend(l.names.unwrap_or_default().into_iter().filter(|n| n.to_lowercase().contains(wanted)).map(|n| (p, n)));
    }
    out.truncate(16);
    out
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    let marks = List::measure(ui, a.w, p).1;
    List::cards(ui, a.w, &marks);
    let mut l = List::new(ui, a, false, None);
    l.marks = marks;
    rows(&mut l, p);
}

/// What a group of rows measures.
const ROW: f32 = 42.0;
const TALL: f32 = 56.0;
const SIDE: f32 = 16.0;

/// Where a row is, and where the line above it begins if there is one.
#[derive(Clone, Copy)]
struct Mark {
    y: f32,
    h: f32,
    line: Option<f32>,
}

pub(super) struct List<'u, 'a, 'p> {
    pub ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    /// The titles of the rows, when somebody searches.
    names: Option<Vec<String>>,
    /// The rows found while measuring. Those that touch share a card.
    marks: Vec<Mark>,
    /// Whether the last thing was a row, so the next one joins it.
    joined: bool,
    first: bool,
}

type Pick<'x> = (&'x str, bool, Change);

impl<'u, 'a, 'p> List<'u, 'a, 'p> {
    fn new(ui: &'u mut Ui<'a, 'p>, a: Rect, dry: bool, names: Option<Vec<String>>) -> Self {
        List { ui, a, dry, names, marks: vec![], joined: false, first: true }
    }
    /// Lay a page out without painting it: how tall it is and where its rows are.
    fn measure(ui: &mut Ui, w: f32, p: Page) -> (f32, Vec<Mark>) {
        let mut l = List::new(ui, rect(0.0, 0.0, w, 1e5), true, None);
        rows(&mut l, p);
        (1e5 - l.a.h, l.marks)
    }
    /// The cards under the rows.
    fn cards(ui: &Ui, w: f32, marks: &[Mark]) {
        for g in marks.chunk_by(|a, b| (a.y + a.h - b.y).abs() < 0.5) {
            let (top, last) = (g[0].y, g[g.len() - 1]);
            ui.p.fill(rect(0.0, top, w, last.y + last.h - top), 14.0, ui.c.card);
            for m in &g[1..] {
                if let Some(x) = m.line {
                    ui.p.fill(rect(x, m.y - 0.5, w - SIDE - x, 1.0), 0.0, ui.c.line);
                }
            }
        }
    }
    pub fn section(&mut self, s: &str) {
        self.a.cut_top(if std::mem::take(&mut self.first) { 0.0 } else { 20.0 });
        let r = self.a.cut_top(26.0);
        self.joined = false;
        if !self.dry {
            self.ui.text(s, rect(r.x + SIDE, r.y, r.w - 2.0 * SIDE, 20.0), 13.0, 600, self.ui.c.dim);
        }
    }
    /// Room for one row; `line`: where the line above it begins.
    fn take(&mut self, h: f32, line: Option<f32>, name: &str) -> Rect {
        if !self.joined && !std::mem::take(&mut self.first) && self.marks.last().is_some_and(|m| (m.y + m.h - self.a.y).abs() < 0.5) {
            self.a.cut_top(10.0);
        }
        self.joined = true;
        let r = self.a.cut_top(h);
        if self.dry {
            self.marks.push(Mark { y: r.y, h: r.h, line });
            if let Some(n) = self.names.as_mut().filter(|_| !name.is_empty()) {
                n.push(name.into());
            }
        }
        r
    }
    /// A title with something quieter below it.
    fn words(&self, q: Rect, w: f32, title: &str, sub: &str) {
        let c = self.ui.c;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 28.0, w, 17.0), 12.0, 400, c.faint);
        }
    }
    /// The frame of one setting, with a control of width `ctl`; returns the place for it.
    pub fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.take(if sub.is_empty() { ROW } else { TALL }, Some(SIDE), title);
        if self.dry {
            return None;
        }
        let q = r.inset(SIDE, 0.0);
        // A long page is painted in pieces; most of it is not in this one.
        if self.ui.p.sees(r) {
            self.words(q, q.w - ctl - 14.0, title, sub);
        }
        Some(q)
    }
    /// Room for something else.
    pub fn block(&mut self, h: f32) -> Option<Rect> {
        self.joined = false;
        self.first = false;
        let r = self.a.cut_top(h);
        (!self.dry).then_some(r)
    }
    /// Something with a picture in front.
    fn led(&mut self, title: &str, sub: &str, ctl: f32) -> Option<(Rect, Rect)> {
        let r = self.take(if sub.is_empty() { ROW } else { TALL }, Some(SIDE + 38.0), title);
        if self.dry {
            return None;
        }
        let mut q = r.inset(SIDE, 0.0);
        let i = q.cut_left(26.0);
        q.cut_left(12.0);
        self.words(q, q.w - ctl - 14.0, title, sub);
        Some((i, q))
    }
    pub fn item(&mut self, glyph: char, on: bool, title: &str, sub: &str, label: &str, act: Act) {
        let w = if label.is_empty() { 0.0 } else { self.ui.p.measure(label, 13.0, 600) + 28.0 };
        let Some((i, q)) = self.led(title, sub, w) else { return };
        self.ui.p.icon(glyph, i, 17.0, if on { self.ui.c.accent } else { self.ui.c.dim });
        if !label.is_empty() {
            self.ui.button(rect(q.right() - w, q.cy() - 14.0, w, 28.0), None, label, Kind::Normal, act).detail = title.into();
        }
    }
    /// The whole row can be clicked.
    fn all(&mut self, q: Rect, title: &str, act: Act) -> &mut Spot {
        let r = rect(5.0, q.y + 4.0, q.right() + SIDE - 10.0, q.h - 8.0);
        self.ui.spot(r, title, 10.0, act)
    }
    /// One of several.
    pub fn choice(&mut self, glyph: char, title: &str, on: bool, act: Act) {
        let Some((i, q)) = self.led(title, "", 24.0) else { return };
        let c = self.ui.c;
        self.ui.p.icon(glyph, i, 16.0, if on { c.accent } else { c.dim });
        if on {
            self.ui.p.icon(g::CHECK, rect(q.right() - 20.0, q.y, 20.0, q.h), 13.0, c.accent);
        }
        self.all(q, title, act).role = Role::Radio(on);
    }
    /// A row that leads somewhere else.
    pub fn link(&mut self, title: &str, sub: &str, act: Act) {
        let Some(q) = self.row(title, sub, 20.0) else { return };
        let (x, y, c) = (q.right() - 8.0, q.cy(), self.ui.c.faint);
        self.ui.p.line((x - 7.0, y + 3.5), (x, y - 3.5), 1.5, c);
        self.ui.p.line((x - 5.5, y - 3.5), (x, y - 3.5), 1.5, c);
        self.ui.p.line((x, y - 3.5), (x, y + 2.0), 1.5, c);
        self.all(q, title, act).detail = sub.into();
    }
    pub fn app(&mut self, exe: &str, title: &str, sub: &str, switch: Option<(bool, Act)>) {
        let Some((i, q)) = self.led(title, sub, 48.0) else { return };
        self.ui.picture(&IconRef::File(exe.into()), i.center(24.0, 24.0));
        if let Some((on, act)) = switch {
            self.ui.toggle(q, on, title, act);
        }
    }
    pub fn value(&mut self, title: &str, value: &str) {
        let w = (self.a.w - 32.0) * 0.68;
        if let Some(q) = self.row(title, "", w) {
            self.ui.right(value, rect(q.right() - w, q.y, w, q.h), 13.0, 400, self.ui.c.dim);
        }
    }
    pub fn slide(&mut self, title: &str, sub: &str, v: f32, glyph: Option<char>, s: Slide) {
        if let Some(q) = self.row(title, sub, 280.0) {
            let r = rect(q.right() - 230.0, q.cy() - 14.0, 230.0, 28.0);
            if let Some(gl) = glyph {
                self.ui.p.icon(gl, rect(r.x - 28.0, r.y, 20.0, r.h), 15.0, self.ui.c.dim);
            }
            self.ui.knob(r, v, title, s);
        }
    }
    /// How full something is, in parts of different colours.
    pub fn meter(&mut self, title: &str, sub: &str, value: &str, parts: &[(f32, Color)]) {
        let r = self.take(86.0, None, title);
        if self.dry || !self.ui.p.sees(r) {
            return;
        }
        let c = self.ui.c;
        let mut q = r.inset(SIDE, 12.0);
        let mut top = q.cut_top(20.0);
        self.ui.right(value, top.cut_right(200.0), 12.5, 400, c.dim);
        self.ui.text(title, top, 13.5, 600, c.text);
        self.ui.text(sub, q.cut_top(18.0), 12.0, 400, c.faint);
        q.cut_top(8.0);
        let b = q.cut_top(14.0);
        self.ui.p.fill(b, 7.0, c.track);
        let mut x = b.x;
        let n = parts.iter().filter(|p| p.0 > 0.0).count();
        for (i, (v, col)) in parts.iter().filter(|p| p.0 > 0.0).enumerate() {
            let w = b.w * v.clamp(0.0, 1.0);
            // Round where the bar begins and ends, straight between the parts.
            let s = rect(x, b.y, w, b.h);
            let q = 7.0_f32.min(w / 2.0);
            self.ui.p.fill(s, if i == 0 || i + 1 == n { q } else { 0.0 }, *col);
            if n > 1 && i == 0 {
                self.ui.p.fill(rect(x + w / 2.0, b.y, w / 2.0, b.h), 0.0, *col);
            } else if n > 1 && i + 1 == n {
                self.ui.p.fill(rect(x, b.y, w / 2.0, b.h), 0.0, *col);
            }
            x += w;
            if i + 1 < n {
                self.ui.p.fill(rect(x - 1.0, b.y, 1.0, b.h), 0.0, Color::BLACK.alpha(0.3));
            }
        }
    }
    pub fn legend(&mut self, col: Color, name: &str, value: &str, open: &str) {
        let r = self.take(32.0, None, "");
        if self.dry {
            return;
        }
        let c = self.ui.c;
        let mut q = r.inset(SIDE, 0.0);
        self.ui.p.circle(q.x + 5.0, q.cy(), 5.0, col);
        q.cut_left(20.0);
        if !open.is_empty() {
            self.ui.spot(r.inset(6.0, 1.0), name, 9.0, Act::Url(open.into())).detail = value.into();
        }
        self.ui.right(value, q.cut_right(120.0), 12.5, 400, c.dim);
        self.ui.text(name, q, 13.0, 400, c.text);
    }
    /// A little air at the end of a card.
    pub fn air(&mut self, h: f32) {
        self.take(h, None, "");
    }
    /// One of a few next to each other, one of many in a menu.
    pub fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let w = (items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 24.0) * items.len() as f32;
        if items.len() <= 3 && w < (self.a.w - 32.0) * 0.52 {
            let Some(q) = self.row(title, sub, w) else { return };
            let from = self.ui.out.spots.len();
            self.ui.segments(rect(q.right() - w, q.cy() - 15.0, w, 30.0), items);
            self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
            return;
        }
        self.menu(title, sub, items);
    }
    pub fn menu(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let now = items.iter().find(|i| i.1).map_or("", |i| &i.0);
        let w = self.ui.p.measure(now, 13.0, 400) + 38.0;
        let Some(q) = self.row(title, sub, w) else { return };
        self.ui.popup(rect(q.right() - w + 8.0, q.cy() - 14.0, w, 28.0), now, Rc::new(items.to_vec())).detail = title.into();
    }
    pub fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    pub fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(q) = self.row(title, sub, 46.0) {
            self.ui.toggle(q, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        let v: Vec<_> = items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect();
        self.choose(title, sub, &v);
    }
    pub fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 28.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 14.0, w, 28.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    /// Several of them, the last one at the edge.
    pub fn buttons(&mut self, title: &str, sub: &str, all: &[(&str, Act)]) {
        let wide: Vec<f32> = all.iter().map(|b| self.ui.p.measure(b.0, 13.0, 600) + 28.0).collect();
        let w = wide.iter().sum::<f32>() + 8.0 * (all.len() - 1) as f32;
        if let Some(q) = self.row(title, sub, w) {
            let mut x = q.right() - w;
            for ((label, act), w) in all.iter().zip(wide) {
                self.ui.button(rect(x, q.cy() - 14.0, w, 28.0), None, label, Kind::Normal, act.clone()).detail = title.into();
                x += w + 8.0;
            }
        }
    }
    pub fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 32.0) * 0.38;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 15.0, w, 30.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    pub fn note(&mut self, s: &str) {
        let w = self.a.w - 2.0 * SIDE;
        let h = self.ui.p.shared().measure(s, 12.0, 400, Some(w)).1;
        self.first = false;
        self.joined = false;
        let r = self.a.cut_top(h + 14.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + SIDE, r.y + 7.0, w, h), 12.0, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

/// Kept looks, and the two that change with the sun.
fn themes(l: &mut List) {
    let st = l.ui.st;
    let t = &st.cfg.themes;
    l.section(tr("Themes"));
    l.buttons(tr("Everything at once"), tr("Panels, programs and Windows"), &[(tr("Light"), Act::Wear(None, false)), (tr("Dark"), Act::Wear(None, true))]);
    for (n, d) in t.kept.iter().enumerate() {
        let mut what = vec![if d.dark { tr("Dark") } else { tr("Light") }.to_string()];
        if !d.wallpaper.is_empty() {
            what.push(rancor_platform::util::file_stem(&d.wallpaper));
        }
        l.buttons(&d.name, &what.join(" · "), &[(tr("Remove"), Act::DressForget(n)), (tr("Apply"), Act::Wear(Some(n), false))]);
    }
    l.field(tr("Keep how it looks now"), tr("Wallpaper, colours, pointer and sounds. Type a name and press Enter"), Field::Dress, tr("Name"));
    let town = st.cfg.weather.town.as_ref().map(|t| t.name.as_str());
    let when = match town {
        Some(n) => format!("{} · {n}", tr("At sunrise and sunset")),
        None => tr("At 7 in the morning and 7 in the evening; with a town for the weather, at sunrise and sunset").to_string(),
    };
    l.toggle(tr("Change with day and night"), &when, t.sun, |c| c.themes.sun ^= true);
    if t.sun {
        let all = |now: &str, plain: &'static str, set: fn(&mut Config, String)| -> Vec<_> {
            let one = |label: String, name: String| (label, name == now, Act::Set(Rc::new(move |c: &mut Config| set(c, name.clone()))));
            [one(plain.into(), String::new())].into_iter().chain(t.kept.iter().map(|d| one(d.name.clone(), d.name.clone()))).collect()
        };
        l.menu(tr("By day"), "", &all(&t.day, tr("Light"), |c, n| c.themes.day = n));
        l.menu(tr("At night"), "", &all(&t.night, tr("Dark"), |c, n| c.themes.night = n));
    }
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::World => tr("World clock"),
        Island::Menu => tr("Menu bar"),
        Island::Second => tr("Island"),
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        p if p.of_windows() => super::system::rows(l, p),
        Page::General => {
            l.section(tr("Basics"));
            l.pick(tr("Language"), "", picks!(cfg.general.language, general.language; tr("Automatic") => Lang::Auto, "English" => Lang::En, "Polski" => Lang::Pl));
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, "24 h" => Clock::H24, "12 h" => Clock::H12));
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.section("Windows");
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Open folders in Files"), tr("From the dock, the menus and search; otherwise in Explorer"), cfg.general.files, |c| c.general.files ^= true);
            l.toggle(tr("Open and save with Files"), tr("When a program asks for a file. Those that run as administrator keep the Windows dialog"), cfg.general.pickers, |c| c.general.pickers ^= true);
            l.toggle(tr("Step aside for games"), tr("Hides everything and lets go of the keyboard while a game is full screen"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
        }
        Page::Look => {
            themes(&mut *l);
            l.section(tr("Glass"));
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Material"),
                match (cfg.look.glass, st.glass) {
                    (Glass::Auto, Glass::Live) => tr("Liquid Glass: this computer is fast enough for it"),
                    (Glass::Auto, _) => tr("Frosted, to go easy on this computer"),
                    (Glass::Live, _) => tr("Everything behind it shines through, as it moves"),
                    (Glass::Wallpaper, _) => tr("The wallpaper shines through. Light work for any computer"),
                    _ => tr("One colour, the least work of all"),
                },
                picks!(cfg.look.glass, look.glass; tr("Automatic") => Glass::Auto, "Liquid Glass" => Glass::Live, tr("Frosted") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            l.slide(tr("Tint"), tr("From clear to tinted; text stays readable"), (cfg.look.tint - TINT.0) / (TINT.1 - TINT.0), None, Slide::Tint);
            accent(l);
            l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
            l.section("Windows");
            l.switch(tr("Dark programs"), tr("The Windows theme, which most programs follow"), st.sys.dark_apps, Act::System(Do::Dark(!st.sys.dark_apps)));
            let (all, now) = &st.sys.pointers;
            if !all.is_empty() {
                l.menu(tr("Pointer"), "", &all.iter().map(|n| (n.clone(), n == now, Act::System(Do::Pointers(n.clone())))).collect::<Vec<_>>());
            }
            let (all, now) = &st.sys.sounds;
            if !all.is_empty() {
                l.menu(tr("Sounds"), tr("Those Windows makes when something happens"), &all.iter().map(|(id, n)| (n.clone(), id == now, Act::System(Do::Sounds(id.clone())))).collect::<Vec<_>>());
            }
            l.switch(tr("Transparency"), "", st.look.transparency, Act::System(Do::Transparency(!st.look.transparency)));
            l.switch(tr("Animations"), "", st.look.animations, Act::System(Do::Animations(!st.look.animations)));
        }
        Page::Bar => {
            let mac = st.mac();
            l.section(tr("Style"));
            l.pick(
                tr("What the bar is"),
                if mac { tr("A menu bar along the top and a dock at the bottom") } else { tr("One row of islands around the pill") },
                picks!(cfg.bar.style, bar.style; tr("Pill") => Style::Pill, "Mac" => Style::Mac),
            );
            if mac {
                l.section(tr("Dock"));
                l.pick(tr("Icons"), tr("Clear ones are glass without colour"), picks!(cfg.bar.look, bar.look; tr("Colour") => Icons::Colour, tr("Clear glass") => Icons::Clear));
                l.slide(tr("Size"), "", (cfg.bar.size - ICON.0) / (ICON.1 - ICON.0), None, Slide::Dock);
                l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
                if cfg.bar.magnify {
                    l.slide(tr("How much"), "", (cfg.bar.growth - GROWTH.0) / (GROWTH.1 - GROWTH.0), None, Slide::Growth);
                }
                l.pick(tr("Place on the screen"), "", picks!(cfg.bar.side, bar.side; tr("Left") => Edge::Left, tr("Bottom") => Edge::Bottom, tr("Right") => Edge::Right));
                l.toggle(tr("Minimise windows into their app"), tr("Otherwise each of them has a small live picture in the dock"), cfg.bar.minimise, |c| c.bar.minimise ^= true);
                l.toggle(tr("Apps used lately"), tr("Up to three that are closed stay at hand"), cfg.bar.recents, |c| c.bar.recents ^= true);
                l.toggle(tr("Dots for open apps"), tr("A paler one is for what goes on without a window"), cfg.bar.dots, |c| c.bar.dots ^= true);
                l.toggle(tr("Icons hop"), tr("While an app starts, when it wants something, and when a download is there"), cfg.bar.hops, |c| c.bar.hops ^= true);
                l.section(tr("Folders in the dock"));
                l.toggle(tr("Folders and Recycle Bin"), tr("Drag folders and files there to add them, and far out to remove them"), cfg.bar.places, |c| c.bar.places ^= true);
                for k in cfg.bar.stacks.iter().filter(|_| cfg.bar.places) {
                    let gone = k.path.clone();
                    l.button(&super::stack::name(st, &k.path), &st.folder(&k.path), tr("Remove"), Act::Set(Rc::new(move |c| c.bar.stacks.retain(|s| s.path != gone))));
                }
                if cfg.bar.places && !cfg.bar.stacks.iter().any(|s| s.path == rancor_core::config::DOWNLOADS) {
                    l.button(
                        tr("Downloads"),
                        "",
                        tr("Add"),
                        Act::Set(Rc::new(|c| c.bar.stacks.insert(0, rancor_core::config::Stack { path: rancor_core::config::DOWNLOADS.into(), ..Default::default() }))),
                    );
                }
            }
            l.section(tr("Position"));
            if !mac {
                l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            }
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            l.pick(
                tr("Hide by itself"),
                tr("Touch the edge of the screen to bring it back"),
                picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
            );
            match cfg.bar.hide {
                _ if mac => {
                    l.toggle(tr("Keep space for the bar"), tr("Maximised windows end at the menu bar and the dock"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true);
                    l.note(tr("Only the dock hides, the menu bar stays."));
                }
                Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows end above it"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
                Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
                Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
            }
            l.section(if mac { tr("In the menu bar") } else { tr("Islands") });
            if !mac {
                l.note(tr("Drag islands along the bar to arrange them."));
            }
            for i in Island::ALL.iter().copied().filter(|i| !i.fixed()) {
                let on = cfg.bar.order.contains(&i);
                l.switch(island_name(i), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != i) } else { c.bar.order.push(i) })));
            }
            l.section(tr("Corners of the screen"));
            l.note(tr("Push the pointer into a corner and this happens."));
            for (i, name) in [tr("Upper left"), tr("Upper right"), tr("Lower left"), tr("Lower right")].into_iter().enumerate() {
                let on = cfg.bar.corners[i];
                let items: Vec<Pick> = Corner::ALL
                    .iter()
                    .map(|&c| {
                        let label = match c {
                            Corner::Off => tr("Nothing"),
                            Corner::Windows => tr("All windows"),
                            Corner::Desktop => tr("Desktop"),
                            Corner::Search => tr("Start and search"),
                            Corner::Home => tr("Home panel"),
                            Corner::Quick => tr("Quick settings"),
                            Corner::Lock => tr("Lock"),
                        };
                        (label, on == c, Rc::new(move |x: &mut Config| x.bar.corners[i] = c) as Change)
                    })
                    .collect();
                l.pick(name, "", &items);
            }
            l.section(tr("Apps"));
            if !mac {
                l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            }
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        }
        Page::Island => {
            use rancor_core::config::{Live, Outline};
            let i = &cfg.island;
            if !st.mac() {
                l.note(tr("The island lives in the menu bar. Choose the style with a menu bar and a dock to have it."));
            }
            l.toggle(tr("Island in the menu bar"), tr("What goes on right now, in the middle of the upper edge"), i.on, |c| c.island.on ^= true);
            if !i.on {
                return;
            }
            l.pick(tr("Shape"), "", picks!(i.shape, island.shape; tr("Notch") => Outline::Notch, tr("Pill") => Outline::Pill));
            if i.shape == Outline::Pill {
                l.toggle(tr("Black"), tr("Otherwise it is made of glass, like the rest"), i.ink, |c| c.island.ink ^= true);
            }
            l.toggle(tr("Open by pointing"), tr("Otherwise it takes a click"), i.peek, |c| c.island.peek ^= true);
            l.toggle(tr("Two at a time"), tr("A second thing gets a small island next to the first"), i.second, |c| c.island.second ^= true);
            l.toggle(tr("Keep the title of the song"), tr("Otherwise it comes up when a song begins"), i.words, |c| c.island.words ^= true);
            l.toggle(tr("Stay when nothing goes on"), "", i.rest, |c| c.island.rest ^= true);
            l.section(tr("What it shows"));
            for x in Live::ALL {
                let on = !i.off.contains(&x);
                let sub = match x {
                    Live::Downloads => tr("Files that a browser saves in Downloads"),
                    Live::Events => tr("What begins within the hour"),
                    Live::Agents => tr("Threads of T3 Code"),
                    Live::Privacy => tr("Who has begun to listen or to look"),
                    _ => "",
                };
                l.switch(super::live::name(x), sub, on, Act::Set(Rc::new(move |c| if on { c.island.off.push(x) } else { c.island.off.retain(|o| *o != x) })));
            }
            l.note(tr("Volume, headphones, notifications, codes and screenshots show up in it as well. Drop files on it and they wait there. It also has a mirror; the camera is on only while you look into it. Right-click it to hide something until it is over."));
        }
        Page::Home => {
            l.section(tr("What the pill opens"));
            l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
            l.toggle(tr("Lyrics"), tr("The line being sung, instead of the title. Asks LRCLIB for them by the title of the song"), cfg.home.lyrics, |c| c.home.lyrics ^= true);
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        }
        Page::Search => {
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
            l.section(tr("Start"));
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
        }
        Page::Phone => super::messages::page(l),
        Page::Alerts => {
            l.section(tr("Notifications"));
            l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Show in the pill"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; "4 s" => 4, "6 s" => 6, "10 s" => 10, "20 s" => 20));
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            if cfg.general.shots {
                l.toggle(tr("Keep screenshots in Pictures"), tr("In the folder Screenshots. Otherwise they stay only among what you copied"), cfg.general.shots_folder, |c| {
                    c.general.shots_folder ^= true
                });
            }
            l.section("T3 Code");
            l.pick(
                tr("Agents"),
                if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
            l.section(tr("From other programs"));
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
            l.button(tr("Windows shows its own banners too"), tr("You can switch them off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
        }
        Page::Desktop => {
            let d = &cfg.desktop;
            l.section(tr("Icons"));
            l.toggle(tr("Rancor's own desktop"), tr("Icons that stay in place, stacks, Quick Look and a glass menu. Those of Windows rest meanwhile"), d.on, |c| c.desktop.on ^= true);
            if d.on {
                l.toggle(tr("Stacks"), tr("Files of a kind lie on each other, a click spreads them out"), d.stacks, |c| c.desktop.stacks ^= true);
                l.pick(tr("Begin at"), "", picks!(d.right, desktop.right; tr("The right") => true, tr("The left") => false));
                l.pick(tr("Icon size"), "", picks!(d.size, desktop.size; tr("Small") => 48, tr("Normal") => 64, tr("Large") => 88));
                l.section(tr("Live wallpaper"));
                if d.live.is_empty() {
                    l.button(tr("A video as the wallpaper"), tr("It rests while windows cover it, and makes no sound"), tr("Choose…"), Act::ChooseFilm);
                } else {
                    let off = Act::Set(Rc::new(|c: &mut Config| c.desktop.live.clear()));
                    l.buttons(&rancor_platform::util::file_stem(&d.live), tr("It rests while windows cover it, and makes no sound"), &[(tr("Remove"), off), (tr("Choose…"), Act::ChooseFilm)]);
                    l.toggle(tr("Also on battery"), tr("Moving pictures use power"), d.live_on_battery, |c| c.desktop.live_on_battery ^= true);
                }
            }
            l.section(tr("Widgets"));
            for p in rancor_core::config::Piece::ALL {
                let on = d.widgets.iter().any(|w| w.piece == p);
                l.switch(
                    super::centre::label(p).1,
                    "",
                    on,
                    Act::Set(Rc::new(move |c: &mut Config| {
                        let v = &mut c.desktop.widgets;
                        match v.iter().position(|w| w.piece == p) {
                            Some(i) => _ = v.remove(i),
                            None => v.push(rancor_core::config::Put { piece: p, at: None }),
                        }
                    })),
                );
            }
            l.note(tr("Pull a widget to where you want it. The right button removes it."));
            l.note(tr("Your files stay where they are, in the folder Desktop. When Rancor ends, the icons of Windows are back."));
        }
        Page::Tiles => {
            let t = &cfg.tiles;
            l.section(tr("Side by side"));
            l.toggle(tr("Pull windows to the edges"), tr("Sides for halves, corners for quarters, the bottom for thirds. Alt moves freely"), t.edges, |c| c.tiles.edges ^= true);
            l.toggle(tr("Win + arrow keys"), tr("Again for a third and two thirds, with Shift to the next screen"), t.keys, |c| c.tiles.keys ^= true);
            l.pick(tr("Space between windows"), "", picks!(t.gap, tiles.gap; tr("None") => 0, tr("Small") => 4, tr("Normal") => 8, tr("Large") => 14));
            l.section(tr("Layouts"));
            for (n, a) in st.layouts.iter().enumerate() {
                let what = plural(a.seats.len() as u64, "window", "windows", ["okno", "okna", "okien"]);
                l.buttons(&a.name, &what, &[(tr("Remove"), Act::LayoutForget(n)), (tr("Open"), Act::Layout(n))]);
            }
            l.field(tr("Keep the windows as they are now"), tr("Type a name and press Enter. Later, search for it or choose it here"), Field::Layout, tr("Name"));
            l.section(tr("Around windows"));
            l.toggle(tr("Red, yellow and green buttons"), tr("Over those of the window in front, in the colour of its title bar"), t.lights, |c| c.tiles.lights ^= true);
            l.toggle(tr("Mark the window in front"), tr("With a line in the accent colour"), t.border, |c| c.tiles.border ^= true);
            l.pick(
                tr("Corners"),
                "",
                picks!(t.corners, tiles.corners; tr("Like Windows") => Corners::Auto, tr("Round") => Corners::Round, tr("Slightly round") => Corners::Small, tr("Square") => Corners::Square),
            );
            l.toggle(tr("Title bars like the panels"), tr("In programs that let Windows draw their title bar"), t.titles, |c| c.tiles.titles ^= true);
            l.note(tr("Nothing in other programs is changed. When Rancor ends, all of this is as Windows does it."));
        }
        Page::Keys => {
            l.section(tr("Taken over from Windows"));
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+B, Win+N, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            l.toggle("Ctrl+Shift+Esc", tr("The Activity Monitor instead of the Task Manager"), cfg.general.activity_key, |c| c.general.activity_key ^= true);
            l.toggle("Win+Tab", tr("All windows next to each other, and the desktops above them"), cfg.general.overview, |c| c.general.overview ^= true);
            l.toggle("Win+Shift+S", tr("A picture of an area, a window or the screen, or the text there; Print Screen does it too"), cfg.general.shots, |c| c.general.shots ^= true);
            l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + Tab", tr("All windows")),
                ("Win + A", tr("Quick settings")),
                ("Win + N", tr("Notifications")),
                ("Win + B", tr("Apps in the background")),
                ("Win + ← ↑ → ↓", tr("Put the window at an edge")),
                ("Win + V", tr("What you copied")),
                ("Win + Shift + S", tr("Screenshot")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                if let Some(q) = l.row(t, "", 190.0) {
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.p.fill(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
                }
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::Ai => {
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            if st.claude_ready {
                l.row("Claude Code", tr("Connected: limits update while you use it"), 0.0);
            } else {
                l.button("Claude Code", tr("Reads your limits from its status line, never your account"), tr("Connect"), Act::ClaudeSetup);
            }
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { rancor_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("How much to show"),
                tr("A click always shows everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let on = cfg.bar.order.contains(&Island::Ai);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::Ai) } else { c.bar.order.push(Island::Ai) })));
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("World clock"));
            if !cfg.feeds.world.is_empty() {
                l.button(&rancor_platform::zone::city(&cfg.feeds.world), &cfg.feeds.world, tr("Remove"), Act::Set(Rc::new(|c| c.feeds.world.clear())));
            }
            l.field(tr("City"), tr("A large city, for its time zone"), Field::World, "London");
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("There is no account and no tracking. Notes, codes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.section(tr("What goes online"));
            l.note(tr("Nothing, until you switch it on: weather (Open-Meteo), lyrics (LRCLIB gets the title and artist of the song), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
            if rancor_core::release::REPO.is_some() {
                l.note(tr("One thing is on from the start: Rancor asks GitHub whether there is a new version. Turn it off under About."));
            }
            l.button(tr("Your data"), "", tr("Open folder"), Act::Url(rancor_platform::util::data_dir().to_string_lossy().into_owned()));
        }
        Page::About => {
            l.section(rancor_core::APP);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| format!("{} {}", tr("looked at"), st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                _ if rancor_core::release::REPO.is_none() => drop(l.row(&title, "", 0.0)),
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (_, Some(r)) => l.button(&title, &tr("Rancor {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            if rancor_core::release::REPO.is_some() {
                l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
            }
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            l.note(tr("Built on Smooth by fursonek and contributors."));
            l.button(tr("Welcome"), tr("The first minute again, claws and all"), tr("Show"), Act::Open(What::Welcome(0)));
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
        }
        _ => {}
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 290.0) else { return };
    let c = l.ui.c;
    let choices = ["", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let col = rancor_core::color::Color::parse(hex).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if hex.is_empty() {
            l.ui.center("A", r, 11.0, 600, rancor_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = if hex.is_empty() { tr("Automatic") } else { hex };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}
