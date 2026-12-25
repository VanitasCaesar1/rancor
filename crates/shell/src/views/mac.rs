//! The other style of the bar: a menu bar along the top and a dock at the bottom.
use super::bar::{net_glyph, percent, sky_glyph, volume_glyph, Flow};
use crate::layout;
use crate::state::*;
use crate::ui::*;
use rancor_compose::Painter;
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::config::Icons;
use rancor_core::date::{minutes, Date};
use rancor_core::i18n::{plural, tr, weekday_short};
use rancor_core::{rect, Rect};

/// Room around an icon of the dock, for what hangs over its edge.
pub const ROOM: f32 = 7.0;
/// Above the icons, and below them with the dot of an open app.
const TOP: f32 = 9.0;

/// Something in the menu bar that can be clicked, with some room at its sides.
fn title(f: &mut Flow, side: f32, label: &str, detail: String, act: Act, draw: impl FnOnce(&mut Flow)) {
    let from = f.x;
    f.gap(side);
    draw(f);
    f.gap(side);
    let r = rect(from, 2.0, f.x - from, f.h - 4.0);
    if let Some(ui) = &mut f.ui {
        let s = ui.spot(r, label, 7.0, act);
        s.alt = Act::Open(What::Menu(Menu::Bar));
        s.detail = detail;
    }
}

/// The left side: the mark, the app in front and its menus.
pub(super) fn menus(f: &mut Flow, st: &State) {
    let c = f.c;
    let menu = |m| Act::Open(What::Menu(m));
    f.gap(6.0);
    title(f, 10.0, rancor_core::APP, String::new(), menu(Menu::System), |f| f.add(16.0, |ui, r| mark(ui.p, &c, r.center(15.0, 15.0))));
    let front = st.front();
    let name = front.map_or(tr("Desktop").to_string(), |id| st.app_name(id));
    let w = f.sh.measure(&name, 13.0, 700, None).0.min(200.0).ceil() + 1.0;
    title(f, 9.0, &name, String::new(), menu(Menu::Front), |f| f.add(w, |ui, r| ui.text(&name, r, 13.0, 700, c.text)));
    if front.is_some() {
        for (t, m) in [(tr("File"), Menu::Do), (tr("Edit"), Menu::Edit), (tr("View"), Menu::View), (tr("Window"), Menu::Window)] {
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
    title(f, 8.0, tr("Home"), rancor_core::i18n::long_date(day) + ", " + &st.clock(minutes(st.now)), Act::Toggle(What::Home), |f| {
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
    Icon(std::rc::Rc<rancor_compose::Bitmap>),
    Letter(String),
    Grid,
    Downloads,
    Bin(bool),
}
impl PartialEq for Pic {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Pic::Icon(a), Pic::Icon(b)) => std::rc::Rc::ptr_eq(a, b),
            (Pic::Letter(a), Pic::Letter(b)) => a == b,
            (Pic::Bin(a), Pic::Bin(b)) => a == b,
            (Pic::Grid, Pic::Grid) | (Pic::Downloads, Pic::Downloads) => true,
            _ => false,
        }
    }
}

/// The keys of the parts that are not apps.
pub const GRID: &str = "start:";
const DOWNLOADS: &str = "downloads:";
const BIN: &str = "bin:";

pub fn dock(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let d = layout::dock(st, ui.ctx.w);
    let clear = st.cfg.bar.look == Icons::Clear;
    let mut x = layout::DOCK_PAD;
    let item = |ui: &mut Ui, x: &mut f32, key: &str, pic: Pic, badge: u32, label: &str, tip: String, act: Act, alt: Act| {
        let i = rect(*x + (d.slot - d.icon) / 2.0, TOP, d.icon, d.icon);
        ui.out.sprites.push(Sprite { key: key.into(), r: rect(i.x - ROOM, i.y - ROOM, i.w + 2.0 * ROOM, i.h + ROOM), draw: Drawn::Dock { pic, clear, badge }, magnify: true });
        let s = ui.spot(rect(*x, 0.0, d.slot, d.h), label, 12.0, act);
        // The icon itself answers the pointer.
        s.glow = None;
        s.alt = alt;
        s.tip = Some(tip);
        s.pic = Some(key.into());
        *x += d.slot;
        i
    };
    let line = |ui: &mut Ui, x: &mut f32, key: &str| {
        let r = rect(*x + (layout::DOCK_SEP - 1.0) / 2.0, TOP + 3.0, 1.0, d.icon - 6.0);
        ui.out.sprites.push(Sprite { key: key.into(), r, draw: Drawn::Dot(c.text.alpha(0.2)), magnify: false });
        *x += layout::DOCK_SEP;
    };
    item(ui, &mut x, GRID, Pic::Grid, 0, tr("Start"), tr("Start").into(), Act::Toggle(What::Start), Act::Open(What::Menu(Menu::Power)));
    let mut pinned = true;
    for t in &st.tasks {
        if pinned && !t.pinned && st.tasks[0].pinned {
            line(ui, &mut x, "line:apps");
        }
        pinned = t.pinned;
        let name = st.app_name(&t.id);
        let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows", ["okno", "okna", "okien"])) };
        let pic = match st.icon(&key(st, &t.id)) {
            Some(b) => Pic::Icon(b),
            None => Pic::Letter(name.clone()),
        };
        let menu = Act::Open(What::Menu(Menu::App(t.id.clone())));
        let i = item(ui, &mut x, &t.id, pic, st.badge(&t.id), &format!("{name}{open}"), name.clone(), Act::App(t.id.clone()), menu);
        ui.out.spots.last_mut().unwrap().drag = Some(t.id.clone());
        if !t.windows.is_empty() {
            let col = if st.alert(t) { c.warn } else { c.text.alpha(0.78) };
            ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(i.cx() - 2.0, d.h - 7.0, 4.0, 4.0), draw: Drawn::Dot(col), magnify: false });
        }
    }
    if st.cfg.bar.places {
        line(ui, &mut x, "line:places");
        let place = |p: &str| Act::Url(p.into());
        item(ui, &mut x, DOWNLOADS, Pic::Downloads, 0, tr("Downloads"), tr("Downloads").into(), place("shell:Downloads"), Act::Open(What::Menu(Menu::Bar)));
        item(ui, &mut x, BIN, Pic::Bin(st.bin_full), 0, tr("Recycle Bin"), tr("Recycle Bin").into(), place("shell:RecycleBinFolder"), Act::Open(What::Menu(Menu::Bin)));
    }
}
/// The picture of an app on its tile.
fn key(st: &State, id: &str) -> String {
    let look = match (st.cfg.bar.look, st.pal.dark) {
        (Icons::Clear, true) => "cd",
        (Icons::Clear, false) => "cl",
        (Icons::Colour, true) => "fd",
        (Icons::Colour, false) => "fl",
    };
    format!("{}{look}:{}", crate::icons::TILE, st.cfg.bar.icons.get(id).map_or(id, |s| s))
}

pub fn draw_pic(p: &Painter, c: &Palette, pic: &Pic, clear: bool, badge: u32, r: Rect) {
    let a = rect(r.x + ROOM, r.y + ROOM, r.w - 2.0 * ROOM, r.h - ROOM);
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
        Pic::Downloads => folder(p, a, clear),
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
fn folder(p: &Painter, a: Rect, clear: bool) {
    let part = |x: f32, y: f32, w: f32, h: f32| rect(a.x + a.w * x, a.y + a.h * y, a.w * w, a.h * h);
    let [back, top, low, ink] = if clear { [0x77777b, 0x9d9da1, 0x7f7f83, 0x626266] } else { [0x2f8fd8, 0x7cc8fb, 0x3fa2ec, 0x1f74bd] }.map(rgb);
    let q = a.w * 0.07;
    p.fill(part(0.05, 0.13, 0.42, 0.3), q, back);
    p.fill(part(0.05, 0.2, 0.9, 0.5), q, back);
    let front = part(0.05, 0.29, 0.9, 0.58);
    p.fill_gradient(front, q, &[(0.0, top), (1.0, low)], false);
    p.stroke_gradient(front.inset(0.5, 0.5), q, 1.0, &[(0.0, Color::WHITE.alpha(if clear { 0.3 } else { 0.6 })), (0.4, Color::WHITE.alpha(0.08)), (1.0, Color::WHITE.alpha(0.16))], false);
    let (x, y, s, w) = (front.cx(), front.cy(), a.w * 0.1, a.w * 0.036);
    p.ring(x, y, a.w * 0.17, w, 1.0, ink, ink);
    p.line((x, y - s * 0.85), (x, y + s * 0.7), w, ink);
    p.line((x - s * 0.62, y + s * 0.12), (x, y + s * 0.78), w, ink);
    p.line((x + s * 0.62, y + s * 0.12), (x, y + s * 0.78), w, ink);
}
/// A glass basket, narrower at the bottom.
fn bin(p: &Painter, a: Rect, full: bool, dark: bool) {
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
