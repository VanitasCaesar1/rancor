//! The other style of the bar: a menu bar along the top and a dock at the bottom.
use super::bar::{net_glyph, percent, sky_glyph, volume_glyph, Flow};
use crate::layout;
use crate::state::*;
use crate::ui::*;
use rancor_compose::{Bitmap, Painter};
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::config::{Edge, Icons};
use rancor_core::date::{minutes, Date};
use rancor_core::dock::Thing;
use rancor_core::i18n::{plural, tr, weekday_short};
use rancor_core::{rect, Rect};
use std::rc::Rc;

/// Room around an icon of the dock on all sides, for what hangs over its edge.
pub const ROOM: f32 = 7.0;

/// Something in the menu bar that can be clicked, with some room at its sides.
fn title(f: &mut Flow, side: f32, label: &str, detail: String, act: Act, draw: impl FnOnce(&mut Flow)) {
    let from = f.x;
    let c = f.c;
    f.gap(side);
    draw(f);
    f.gap(side);
    let r = rect(from, 2.0, f.x - from, f.h - 4.0);
    if let Some(ui) = &mut f.ui {
        // The one whose menu is open stays lit.
        let lit = matches!((&act, &ui.st.lit.0), (Act::Open(What::Menu(a)), Some(b)) if a == b);
        if lit {
            ui.p.fill(r, 7.0, c.glow);
        }
        let s = ui.spot(r, label, 7.0, act);
        if lit {
            s.glow = None;
        }
        s.alt = Act::Open(What::Menu(Menu::Bar));
        s.detail = detail;
    }
}

/// The left side: the mark, the app in front and its menus.
pub(super) fn menus(f: &mut Flow, st: &State, wide: f32) {
    let c = f.c;
    // The other end of the bar has to stay free, and so does the middle, if the island is there. What does not fit
    // before it goes on behind it.
    let (from, to) = (wide / 2.0 - super::live::REACH, wide / 2.0 + super::live::REACH + 20.0);
    let room = wide * if st.island() { 0.74 } else { 0.6 };
    let menu = |m| Act::Open(What::Menu(m));
    f.gap(6.0);
    title(f, 10.0, rancor_core::APP, String::new(), menu(Menu::System), |f| f.add(16.0, |ui, r| mark(ui.p, &c, r.center(15.0, 15.0))));
    let front = st.front();
    let name = front.map_or(tr("Desktop").to_string(), |id| st.app_name(id));
    let w = f.sh.measure(&name, 13.0, 700, None).0.min(200.0).ceil() + 1.0;
    title(f, 9.0, &name, String::new(), menu(Menu::Front), |f| f.add(w, |ui, r| ui.text(&name, r, 13.0, 700, c.text)));
    if front.is_some() {
        let mut all: Vec<(&str, Menu)> = st.titles.iter().enumerate().map(|(i, (t, h))| (t.as_str(), Menu::Real(*h, i as u32))).collect();
        if all.is_empty() {
            all.extend(st.known_menus().into_iter().enumerate().map(|(i, p)| (tr(p.name), Menu::Known(i))));
        }
        let own = tr("Window");
        // Those of the program come first; ours only if it has none of that name.
        if !all.iter().any(|(t, _)| *t == own || *t == "Window") {
            all.push((own, Menu::Window));
        }
        for (t, m) in all {
            let w = f.sh.measure(t, 13.0, 400, None).0.ceil() + 19.0;
            if st.island() && f.x < to && f.x + w > from {
                f.x = to;
            }
            if f.x + w > room {
                break;
            }
            title(f, 9.0, t, String::new(), menu(m), |f| f.text(t, 13.0, 400, c.text));
        }
    }
}

/// The right end: what is connected, the quick settings, the day and the time.
pub(super) fn status(f: &mut Flow, st: &State) {
    let c = f.c;
    let day = Date::of(st.now);
    let now = format!("{}, {}", if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name }, percent(st.sound.volume));
    if let Some(w) = &st.weather {
        title(f, 7.0, tr("Weather"), super::bar::degrees(st, w.temp), Act::Toggle(What::Weather), |f| {
            f.text(sky_glyph(w.sky, w.day), 12.0, 400, c.text);
            f.gap(4.0);
            f.text(&super::bar::degrees(st, w.temp), 12.5, 400, c.text);
        });
    }
    title(f, 8.0, tr("Quick settings"), now, Act::Toggle(What::Quick(Quick::Main)), |f| {
        if !st.in_use.microphone.is_empty() {
            f.icon(g::MIC, 13.0, c.warn);
            f.gap(8.0);
        }
        if !st.in_use.camera.is_empty() {
            f.icon(g::CAMERA, 13.0, c.good);
            f.gap(8.0);
        }
        if st.sound.muted || st.battery.is_none() {
            f.icon(volume_glyph(st), 14.0, if st.sound.muted { c.dim } else { c.text });
            f.gap(11.0);
        }
        if let Some(b) = &st.battery {
            f.sized(&percent(b.percent as f32 / 100.0), "88%", 12.0, 400, c.text);
            f.gap(5.0);
            f.add(24.0, |ui, r| super::bar::battery(ui, r, b));
            f.gap(11.0);
        }
        f.icon(net_glyph(st), 14.0, if st.net.online { c.text } else { c.dim });
        f.gap(11.0);
        f.add(15.0, |ui, r| switches(ui.p, r.center(15.0, 14.0), c.text));
    });
    let time = |m| format!("{} {}  {}", weekday_short(day.weekday()), day.d, st.clock(m));
    title(f, 8.0, tr("Notification Centre"), rancor_core::i18n::long_date(day) + ", " + &st.clock(minutes(st.now)), Act::Toggle(What::Centre), |f| {
        f.sized(&time(minutes(st.now)), &time(20 * 60), 13.0, 600, c.text);
    });
    f.gap(5.0);
}
/// Two switches, one of them on.
fn switches(p: &Painter, r: Rect, col: Color) {
    let h = 5.8;
    let a = rect(r.x, r.y + 0.4, r.w, h);
    let b = rect(r.x, r.bottom() - h - 0.4, r.w, h);
    p.stroke(a, h / 2.0, 1.2, col);
    p.circle(a.x + h / 2.0, a.cy(), 1.5, col);
    p.fill(b, h / 2.0, col);
    p.circle(b.right() - h / 2.0, b.cy(), 1.6, Color::BLACK.alpha(0.62));
}

/// What an icon in the dock is.
#[derive(Clone)]
pub enum Pic {
    Icon(Rc<Bitmap>),
    /// The picture of a file, in whatever shape it has.
    File(Rc<Bitmap>),
    Letter(String),
    Grid,
    /// A folder with a glyph on it, the papers in it, and how far those look out, in parts of 24.
    Folder(char, Vec<Rc<Bitmap>>, i8),
    /// The way back into the folder that is open.
    Fold(char),
    /// What came into a folder last, lying on top of each other.
    Pile(Vec<Rc<Bitmap>>),
    Bin(bool),
    /// The place of a minimised window this much wider than high, until there is a picture of it.
    Window(f32, Option<Rc<Bitmap>>),
}
impl PartialEq for Pic {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Pic::Icon(a), Pic::Icon(b)) | (Pic::File(a), Pic::File(b)) => Rc::ptr_eq(a, b),
            (Pic::Letter(a), Pic::Letter(b)) => a == b,
            (Pic::Bin(a), Pic::Bin(b)) => a == b,
            (Pic::Folder(a, v, x), Pic::Folder(b, w, y)) => a == b && x == y && (*x == 0 || v.len() == w.len() && v.iter().zip(w).all(|(a, b)| Rc::ptr_eq(a, b))),
            (Pic::Fold(a), Pic::Fold(b)) => a == b,
            (Pic::Pile(a), Pic::Pile(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Rc::ptr_eq(a, b)),
            (Pic::Window(a, x), Pic::Window(b, y)) => a == b && x.as_ref().map(Rc::as_ptr) == y.as_ref().map(Rc::as_ptr),
            (Pic::Grid, Pic::Grid) => true,
            _ => false,
        }
    }
}

/// The place of a window that is this much wider than high, inside a square.
pub fn card(shape: f32, a: Rect) -> Rect {
    a.center(a.w * shape.min(1.0), a.h / shape.max(1.0))
}

pub fn dock(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let d = layout::dock(st, ui.ctx);
    let clear = st.cfg.bar.look == Icons::Clear;
    for (t, at) in layout::cells(st, &d) {
        let name = layout::name_of(st, t);
        let mid = at + d.slot / 2.0;
        // The picture, a number on it, what it is called, what a click and a right click do, and a dot.
        let (pic, badge, label, act, menu, dot) = match t {
            Thing::Line(_) => {
                let r = d.line(at + layout::DOCK_SEP / 2.0);
                ui.out.sprites.push(Sprite { key: name.clone(), r, draw: Drawn::Dot(c.text.alpha(0.2)), magnify: false });
                let s = ui.spot(d.cell(at, layout::DOCK_SEP), tr("Dock"), 12.0, Act::None);
                (s.glow, s.alt, s.drag) = (None, Act::Open(What::Menu(Menu::Dock)), Some(name));
                continue;
            }
            Thing::Gap => continue,
            Thing::Start => (Pic::Grid, 0, tr("Start").to_string(), Act::Toggle(What::Start), Menu::Power, None),
            Thing::App(i) => {
                let t = &st.tasks[i];
                let pic = match st.icon(&key(st, &t.id)) {
                    Some(b) => Pic::Icon(b),
                    None => Pic::Letter(st.app_name(&t.id)),
                };
                // Grey for what goes on without a window.
                let dot = if !t.windows.is_empty() { Some(if st.alert(t) { c.warn } else { c.text.alpha(0.78) }) } else { st.background.contains_key(&t.id).then(|| c.text.alpha(0.3)) };
                (pic, st.badge(&t.id), st.app_name(&t.id), Act::App(t.id.clone()), Menu::App(t.id.clone()), dot)
            }
            Thing::Stack(i) => {
                let k = &st.cfg.bar.stacks[i];
                (stack_pic(st, k), 0, super::stack::name(st, &k.path), Act::Stack(k.path.clone()), Menu::Stack(k.path.clone()), None)
            }
            Thing::Small(h) => {
                let icon = st.owner.get(&h).and_then(|id| st.icon(&key(st, id)));
                let title = st.wins.iter().find(|w| w.hwnd == h).map_or(String::new(), |w| w.title.clone());
                let shape = st.shapes.get(&h).copied().unwrap_or(1.6);
                ui.out.minis.push((h, card(shape, d.icon(at)), icon.clone()));
                (Pic::Window(shape, icon), 0, title, Act::Window(h), Menu::Small(h), None)
            }
            Thing::Bin => (Pic::Bin(st.bin_full), 0, tr("Recycle Bin").to_string(), Act::Url("shell:RecycleBinFolder".into()), Menu::Bin, None),
        };
        // It is drawn there still, but the others have closed the gap.
        let lifted = st.lifted.as_ref() == Some(&name);
        let i = d.icon(at);
        ui.out.sprites.push(Sprite { key: name.clone(), r: i.inset(-ROOM, -ROOM), draw: Drawn::Dock { pic, clear, badge }, magnify: true });
        if lifted {
            continue;
        }
        let open = match t {
            Thing::App(i) if !st.tasks[i].windows.is_empty() => format!(", {}", plural(st.tasks[i].windows.len() as u64, "window", "windows", ["okno", "okna", "okien"])),
            Thing::App(_) if dot.is_some() => format!(", {}", tr("runs in the background")),
            _ => String::new(),
        };
        let s = ui.spot(d.cell(at, d.slot), &format!("{label}{open}"), 12.0, act);
        // The icon itself answers the pointer.
        (s.glow, s.alt, s.tip, s.pic) = (None, Act::Open(What::Menu(menu)), Some(label), Some(name.clone()));
        s.drag = matches!(t, Thing::App(_) | Thing::Stack(_)).then_some(name.clone());
        if let Some(col) = dot.filter(|_| st.cfg.bar.dots) {
            ui.out.sprites.push(Sprite { key: format!("dot:{name}"), r: d.dot(mid, 4.0), draw: Drawn::Dot(col), magnify: false });
        }
    }
}
fn stack_pic(st: &State, k: &rancor_core::config::Stack) -> Pic {
    let dir = st.folder(&k.path);
    let papers = |v: &[rancor_core::listing::Item]| -> Vec<_> { v.iter().filter(|i| !i.folder()).take(3).filter_map(|i| st.icon(&format!("preview:{}", i.path))).collect() };
    if st.unfolded.as_ref() == Some(&k.path) {
        return Pic::Fold(match st.cfg.bar.side {
            Edge::Left => g::LEFT,
            Edge::Right => g::RIGHT,
            _ => g::DOWN,
        });
    }
    match st.shelves.get(&dir) {
        // A file, not a folder.
        Some(None) => match st.icon(&format!("preview:{dir}")) {
            Some(b) => Pic::File(b),
            None => Pic::Letter(super::stack::name(st, &k.path)),
        },
        Some(Some(v)) if k.pile && !v.is_empty() => {
            let top: Vec<_> = v.iter().take(3).filter_map(|i| st.icon(&format!("preview:{}", i.path))).collect();
            if top.is_empty() {
                Pic::Folder(super::stack::glyph(st, &k.path), vec![], 0)
            } else {
                Pic::Pile(top)
            }
        }
        there => {
            let out = st.peek.iter().find(|p| p.0 == k.path).map_or(0, |p| (p.1.value(std::time::Instant::now()) * 24.0).round() as i8);
            Pic::Folder(super::stack::glyph(st, &k.path), there.and_then(|v| v.as_ref()).map_or(vec![], |v| papers(v)), out)
        }
    }
}
/// The picture of an app on its tile.
pub fn key(st: &State, id: &str) -> String {
    let look = match (st.cfg.bar.look, st.pal.dark) {
        (Icons::Clear, true) => "cd",
        (Icons::Clear, false) => "cl",
        (Icons::Colour, true) => "fd",
        (Icons::Colour, false) => "fl",
    };
    format!("{}{look}:{}", crate::icons::TILE, st.cfg.bar.icons.get(id).map_or(id, |s| s))
}

pub fn draw_pic(p: &Painter, c: &Palette, pic: &Pic, clear: bool, badge: u32, r: Rect) {
    let a = r.inset(ROOM, ROOM);
    let round = a.h * rancor_platform::tile::ROUND;
    let glass = |k: f32| {
        let w = |a: f32| Color::WHITE.alpha(a * k);
        p.stroke_gradient(a.inset(0.5, 0.5), round, 1.0, &[(0.0, w(0.62)), (0.45, w(0.1)), (0.6, w(0.1)), (1.0, w(0.4))], true);
    };
    let plate = || {
        let (top, low) = if c.dark { (rgb(0x3c3e44), rgb(0x1f2023)) } else { (rgb(0xfdfdfd), rgb(0xdfe1e6)) };
        let (top, low) = match (clear, c.dark) {
            (true, true) => (rgb(0x292929).alpha(0.46), rgb(0x050505).alpha(0.46)),
            (true, false) => (Color::WHITE.alpha(0.62), Color::WHITE.alpha(0.42)),
            _ => (top, low),
        };
        p.fill_gradient(a, round, &[(0.0, top), (1.0, low)], false);
        glass(if clear { 1.0 } else { 0.55 });
    };
    match pic {
        Pic::Icon(b) => p.image(b, a, 0.0, 1.0),
        Pic::Letter(n) => {
            plate();
            let l: String = n.chars().next().unwrap_or('?').to_uppercase().collect();
            p.text(&l, a, Ui::style(a.h * 0.46, 600, c.text.alpha(0.8), rancor_compose::Align::Center));
        }
        Pic::Grid => {
            plate();
            let (step, q) = (a.w * 0.225, a.w * 0.078);
            let hues = [0xff6961, 0xffb340, 0xffd426, 0x30db5b, 0x66d4cf, 0x409cff, 0x7d7aff, 0xda8fff, 0xff6482];
            for (i, h) in hues.into_iter().enumerate() {
                let (x, y) = (a.cx() + (i % 3) as f32 * step - step, a.cy() + (i / 3) as f32 * step - step);
                p.circle(
                    x,
                    y,
                    q,
                    if clear {
                        if c.dark {
                            Color::WHITE.alpha(0.86)
                        } else {
                            rgb(0x222222).alpha(0.8)
                        }
                    } else {
                        rgb(h)
                    },
                );
            }
        }
        Pic::File(b) => p.image_fit(b, a, 1.0),
        Pic::Folder(sign, papers, out) => folder(p, a, *sign, clear, papers, *out as f32 / 24.0),
        Pic::Fold(way) => {
            plate();
            p.icon(*way, a, a.h * 0.36, c.text.alpha(0.92));
        }
        Pic::Pile(v) => {
            // The last one lies on top, the others look out from behind it.
            for (i, b) in v.iter().enumerate().rev() {
                let k = 1.0 - 0.1 * i as f32;
                let q = rect(a.cx() - a.w * k * 0.44, a.bottom() - a.h * (0.88 + 0.06 * i as f32), a.w * k * 0.88, a.h * k * 0.88);
                p.image_fit(b, q, 1.0 - 0.14 * i as f32);
            }
        }
        Pic::Window(shape, icon) => {
            let a = card(*shape, a);
            p.fill(a, 4.0, if c.dark { rgb(0x2b2c31) } else { rgb(0xf0f1f4) });
            p.stroke(a, 4.0, 1.0, c.line);
            if let Some(b) = icon {
                p.image_fit(b, a.center(a.h.min(a.w) * 0.6, a.h.min(a.w) * 0.6), 1.0);
            }
        }
        Pic::Bin(full) => bin(p, a, *full, c.dark),
    }
    if badge > 0 {
        let t = if badge > 99 { "99+".into() } else { badge.to_string() };
        let w = (p.measure(&t, 11.0, 600) + 10.0).max(18.0);
        let b = rect(r.right() - w - 1.0, r.y + 1.0, w, 18.0);
        let (fill, ink) = if clear { (rgb(0xb6b6ba), rgb(0x1b1b1d)) } else { (rgb(0xff3b30), Color::WHITE) };
        p.fill(b, 9.0, fill);
        p.text(&t, b, Ui::style(11.0, 600, ink, rancor_compose::Align::Center));
    }
}
/// The point of a name, towards the icon.
pub fn tail(p: &Painter, r: Rect, fill: Color, line: Color, to: Edge) {
    let (tip, a, b) = match to {
        Edge::Left => ((r.x, r.cy()), (r.right(), r.y), (r.right(), r.bottom())),
        Edge::Right => ((r.right(), r.cy()), (r.x, r.bottom()), (r.x, r.y)),
        _ => ((r.cx(), r.bottom()), (r.right(), r.y), (r.x, r.y)),
    };
    p.shape(&[a, tip, b], 2.0, &[(0.0, fill), (1.0, fill)], (0.8, line));
}
pub fn folder(p: &Painter, a: Rect, sign: char, clear: bool, papers: &[Rc<Bitmap>], out: f32) {
    let part = |x: f32, y: f32, w: f32, h: f32| rect(a.x + a.w * x, a.y + a.h * y, a.w * w, a.h * h);
    let [back, top, low, ink] = if clear { [0x77777b, 0x9d9da1, 0x7f7f83, 0x626266] } else { [0x2f8fd8, 0x7cc8fb, 0x3fa2ec, 0x1f74bd] }.map(rgb);
    let q = a.w * 0.07;
    p.fill(part(0.05, 0.13, 0.42, 0.3), q, back);
    p.fill(part(0.05, 0.2, 0.9, 0.5), q, back);
    if out > 0.0 {
        // The first one stands in front, the others look out beside it.
        for (b, (x, y)) in papers.iter().zip([(0.27, 0.0), (0.47, 0.06), (0.1, 0.09)]).rev() {
            let q = part(x, 0.34 + (y - 0.3) * out, 0.44, 0.5);
            p.fill(q, a.w * 0.03, rgb(0xf4f4f6));
            p.image(b, q.inset(a.w * 0.015, a.w * 0.015), a.w * 0.02, 1.0);
            p.stroke(q, a.w * 0.03, 0.6, Color::BLACK.alpha(0.22));
        }
    }
    let front = part(0.05, 0.29, 0.9, 0.58);
    p.fill_gradient(front, q, &[(0.0, top), (1.0, low)], false);
    p.stroke_gradient(front.inset(0.5, 0.5), q, 1.0, &[(0.0, Color::WHITE.alpha(if clear { 0.3 } else { 0.6 })), (0.4, Color::WHITE.alpha(0.08)), (1.0, Color::WHITE.alpha(0.16))], false);
    if sign != g::DOWNLOAD {
        return p.icon(sign, front, a.w * 0.28, ink);
    }
    let (x, y, s, w) = (front.cx(), front.cy(), a.w * 0.1, a.w * 0.036);
    p.ring(x, y, a.w * 0.17, w, 1.0, ink, ink);
    p.line((x, y - s * 0.85), (x, y + s * 0.7), w, ink);
    p.line((x - s * 0.62, y + s * 0.12), (x, y + s * 0.78), w, ink);
    p.line((x + s * 0.62, y + s * 0.12), (x, y + s * 0.78), w, ink);
}
/// A glass basket, narrower at the bottom.
pub fn bin(p: &Painter, a: Rect, full: bool, dark: bool) {
    let at = |x: f32, y: f32| (a.cx() + a.w * x, a.y + a.h * y);
    let rim = rect(a.cx() - a.w * 0.4, a.y + a.h * 0.1, a.w * 0.8, a.h * 0.1);
    let line = |k: f32| if dark { Color::WHITE.alpha(k) } else { rgb(0x3a3d44).alpha(k) };
    if full {
        // Sheets of paper that look out of it.
        let sheet = |v: [(f32, f32); 4], top: u32| p.shape(&v.map(|c| at(c.0, c.1)), a.w * 0.02, &[(0.0, rgb(top)), (1.0, rgb(0xb9bac0))], (0.6, Color::BLACK.alpha(0.16)));
        sheet([(-0.3, 0.06), (0.0, -0.03), (0.1, 0.5), (-0.2, 0.56)], 0xe4e5e9);
        sheet([(0.0, -0.01), (0.29, 0.07), (0.2, 0.55), (-0.08, 0.5)], 0xf1f1f4);
        sheet([(-0.13, 0.02), (0.13, 0.0), (0.16, 0.5), (-0.1, 0.52)], 0xffffff);
    }
    let body = [at(-0.375, 0.15), at(0.375, 0.15), at(0.285, 0.95), at(-0.285, 0.95)];
    let fill = if dark { [rgb(0x26262a).alpha(0.5), rgb(0x3c3c42).alpha(0.62), rgb(0x8a8a90).alpha(0.66)] } else { [Color::WHITE.alpha(0.5), rgb(0xe3e6ee).alpha(0.62), rgb(0xb4b9c6).alpha(0.8)] };
    p.shape(&body, a.w * 0.1, &[(0.0, fill[0]), (0.72, fill[1]), (1.0, fill[2])], (1.0, line(0.24)));
    // Light along the left side.
    let (from, to) = (at(-0.31, 0.3), at(-0.245, 0.84));
    p.line(from, to, 1.4, Color::WHITE.alpha(if dark { 0.2 } else { 0.75 }));
    p.fill(rim, rim.h / 2.0, if dark { rgb(0x4a4a50).alpha(if full { 0.35 } else { 0.8 }) } else { Color::WHITE.alpha(0.6) });
    p.stroke_gradient(rim, rim.h / 2.0, 1.4, &[(0.0, line(0.55)), (1.0, line(0.85))], false);
}
