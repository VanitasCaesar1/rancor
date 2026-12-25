//! What comes out of a folder in the dock: as a fan, a grid or a list.
use crate::state::*;
use crate::ui::*;
use rancor_core::color::{rgb, Color};
use rancor_core::config::{Icons, Spread, DOWNLOADS};
use rancor_core::dock::{bend, spread, FAN};
use rancor_core::i18n::tr;
use rancor_core::listing::{Item, Kind};
use rancor_core::{rect, Rect};
use rancor_platform::folder::{known, Known};
use std::path::Path;

/// What a folder or file of the dock is called.
pub fn name(st: &State, path: &str) -> String {
    let dir = st.folder(path);
    match known_as(&dir) {
        Some((n, _)) => n.into(),
        None => Path::new(&dir).file_name().map_or(dir.clone(), |n| n.to_string_lossy().into_owned()),
    }
}
pub fn glyph(st: &State, path: &str) -> char {
    if path == DOWNLOADS {
        return g::DOWNLOAD;
    }
    known_as(&st.folder(path)).map_or(' ', |k| k.1)
}
fn known_as(dir: &str) -> Option<(&'static str, char)> {
    let all = [
        (Known::Downloads, tr("Downloads"), g::DOWNLOAD),
        (Known::Documents, tr("Documents"), g::FILE),
        (Known::Desktop, tr("Desktop"), g::SCREEN),
        (Known::Pictures, tr("Pictures"), g::PICTURE),
        (Known::Music, tr("Music"), g::MUSIC),
        (Known::Videos, tr("Videos"), g::VIDEO),
        (Known::Home, tr("Home folder"), g::HOME),
    ];
    all.into_iter().find(|k| known(k.0).is_some_and(|p| p.eq_ignore_ascii_case(dir.trim_end_matches('\\')))).map(|k| (k.1, k.2))
}

/// The most that is shown; the rest is in Files.
const MOST: usize = 300;
const HEAD: f32 = 42.0;
/// One of the grid: a picture with its name in two lines.
const CELL: (f32, f32) = (104.0, 106.0);
const LINE: f32 = 30.0;
const WIDE: f32 = 300.0;
/// One of the fan, and the room for its name.
const STEP: f32 = 57.0;
const PICTURE: f32 = 48.0;
const NAME: f32 = 330.0;
/// Between the two.
const APART: f32 = 9.0;

fn items<'a>(st: &'a State, dir: &str) -> &'a [Item] {
    let v = st.shelves.get(dir).and_then(|s| s.as_deref()).unwrap_or_default();
    &v[..v.len().min(MOST)]
}
/// How it is shown just now. Only the folder itself can be a fan, not what is below it.
pub fn way(st: &State, key: &str, dir: &str) -> Spread {
    let view = st.stack(key).map_or(Spread::Auto, |s| s.view);
    let upright = st.cfg.bar.side.upright();
    match spread(view, upright) {
        Spread::Fan if dir != st.folder(key) => Spread::Grid,
        v => v,
    }
}
fn columns(n: usize) -> usize {
    ((n as f32 * 1.5).sqrt().ceil() as usize).clamp(3, 7)
}
/// How far the last of a fan sticks out above its place, as its name leans to the left.
fn rise(n: usize) -> f32 {
    (bend(n).1.sin() * NAME * 0.8).max(6.0)
}
/// How much of a folder comes out as a fan. The way to the rest of it stands above that.
fn blades(st: &State, ctx: Ctx, n: usize) -> usize {
    let room = ctx.h - crate::layout::MENU_H - crate::layout::dock(st, ctx).h - 26.0;
    (1..=n.min(FAN)).rev().find(|k| STEP * (k + 1) as f32 + rise(*k) <= room).unwrap_or(0)
}
pub fn size(st: &State, ctx: Ctx, key: &str, dir: &str) -> (f32, f32) {
    let n = items(st, dir).len();
    match way(st, key, dir) {
        Spread::Fan => {
            let n = blades(st, ctx, n);
            ((NAME + PICTURE * 1.2 + bend(n).0 * STEP).ceil(), (STEP * (n + 1) as f32 + rise(n)).ceil())
        }
        Spread::List => (WIDE, HEAD + 16.0 + (n.max(1) as f32 * LINE).min((ctx.h * 0.62).round())),
        _ => {
            let cols = columns(n);
            let rows = n.max(1).div_ceil(cols) as f32;
            (cols as f32 * CELL.0 + 24.0, HEAD + 14.0 + (rows * CELL.1).min((ctx.h * 0.62).round()))
        }
    }
}
/// Where a fan stands: the first thing of it above the icon it comes from, whose middle is at `x`.
pub fn fan_place(x: f32, bottom: f32, s: (f32, f32), w: f32) -> Rect {
    let left = (x - NAME - PICTURE / 2.0).min(w - s.0 - 4.0);
    rect(left.round(), bottom - s.1, s.0, s.1)
}
/// The middle of the first thing of a fan on its page.
pub fn root(s: (f32, f32)) -> (f32, f32) {
    (NAME + PICTURE / 2.0, s.1 - STEP / 2.0)
}

/// What happens with a click: a folder opens in its place, everything else by itself.
fn does(key: &str, i: &Item) -> Act {
    if i.folder() {
        Act::Open(What::Stack(key.into(), i.path.clone()))
    } else {
        Act::Url(i.path.clone())
    }
}
fn picture(i: &Item) -> String {
    format!("{}{}", crate::icons::SHELF, i.path)
}

pub fn draw(ui: &mut Ui, key: &str, dir: &str) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if way(st, key, dir) == Spread::Fan {
        return fan(ui, key, dir);
    }
    let root = st.folder(key);
    let mut h = a.cut_top(HEAD).inset(12.0, 0.0);
    h.cut_top(6.0);
    if dir != root {
        let up = Path::new(dir).parent().map_or(root.clone(), |p| p.to_string_lossy().into_owned());
        ui.icon_button(h.cut_left(30.0).center(28.0, 28.0), g::LEFT, tr("Back"), Act::Open(What::Stack(key.into(), up)));
    } else {
        h.cut_left(6.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::OPEN, tr("Open in Files"), Act::Url(dir.into())).tip = Some(tr("Open in Files").into());
    let title = if dir == root { name(st, key) } else { Path::new(dir).file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()) };
    ui.text(&title, h, 13.5, 600, c.text);
    let list = items(st, dir);
    if list.is_empty() {
        let (glyph, say) = if st.shelves.contains_key(dir) { (g::FOLDER, tr("This folder is empty")) } else { (' ', "") };
        ui.p.icon(glyph, rect(a.x, a.cy() - 24.0, a.w, 24.0), 20.0, c.faint);
        return ui.center(say, rect(a.x, a.cy() + 4.0, a.w, 18.0), 12.5, 400, c.dim);
    }
    let grid = way(st, key, dir) == Spread::Grid;
    let view = if grid { rect(a.x + 12.0, a.y, a.w - 24.0, a.h - 14.0) } else { rect(a.x + 8.0, a.y, a.w - 16.0, a.h - 8.0) };
    let total = if grid { list.len().div_ceil(columns(list.len())) as f32 * CELL.1 } else { list.len() as f32 * LINE };
    ui.out.body = Some((view, total));
}

pub fn body(ui: &mut Ui, key: &str, dir: &str) {
    let (st, c) = (ui.st, ui.c);
    let list = items(st, dir);
    let grid = way(st, key, dir) == Spread::Grid;
    let cols = columns(list.len());
    for (n, i) in list.iter().enumerate() {
        let r = if grid { rect((n % cols) as f32 * CELL.0, (n / cols) as f32 * CELL.1, CELL.0, CELL.1) } else { rect(0.0, n as f32 * LINE, ui.p.area().w, LINE) };
        let s = ui.spot(r.inset(if grid { 2.0 } else { 0.0 }, if grid { 1.0 } else { 0.0 }), i.shown(), if grid { 14.0 } else { 10.0 }, does(key, i));
        s.alt = Act::Open(What::Menu(Menu::File(i.path.clone())));
        s.file = Some(i.path.clone());
        if !ui.p.sees(r) {
            continue;
        }
        if grid {
            let q = rect(r.x, r.y + 9.0, r.w, 56.0);
            show(ui, i, q.center(56.0, 56.0));
            let t = rancor_compose::TextStyle { wrap: true, ..Ui::style(11.5, 400, c.text, rancor_compose::Align::Center) };
            ui.p.text(i.shown(), rect(r.x + 5.0, r.y + 70.0, r.w - 10.0, 31.0), t);
        } else {
            let mut q = r.inset(9.0, 0.0);
            show(ui, i, q.cut_left(20.0).center(20.0, 20.0));
            q.cut_left(10.0);
            if i.folder() {
                ui.p.icon(g::RIGHT, q.cut_right(14.0), 10.0, c.faint);
            }
            ui.text(i.shown(), q, 13.0, 400, c.text);
        }
    }
}
fn show(ui: &Ui, i: &Item, r: Rect) {
    if i.folder() {
        return super::mac::folder(ui.p, r, ' ', ui.st.cfg.bar.look == Icons::Clear, &[], 0.0);
    }
    match ui.st.icon(&picture(i)) {
        Some(b) if matches!(i.kind, Kind::Image | Kind::Video) => {
            let k = (r.w / b.w as f32).min(r.h / b.h as f32);
            let q = r.center(b.w as f32 * k, b.h as f32 * k);
            ui.p.image(&b, q, (r.h * 0.08).max(2.0), 1.0);
            ui.p.stroke(q.inset(0.5, 0.5), (r.h * 0.08).max(2.0), 1.0, ui.c.line);
        }
        Some(b) => ui.p.image_fit(&b, r, 1.0),
        None => ui.p.fill(r.inset(r.w * 0.12, r.h * 0.12), r.h * 0.12, ui.c.card),
    }
}

/// The things stand on the icon they come from and lean to the side more and more. The last one leads to the folder.
fn fan(ui: &mut Ui, key: &str, dir: &str) {
    let st = ui.st;
    let a = ui.p.area();
    let all = st.shelves.get(dir).and_then(|s| s.as_ref()).map_or(0, |v| v.len());
    let list = items(st, dir);
    let list = &list[..blades(st, ui.ctx, list.len())];
    let rest = match all - list.len() {
        0 => tr("Open in Files").to_string(),
        n => tr("{} more in Files").replace("{}", &n.to_string()),
    };
    for k in 0..=list.len() {
        let item = list.get(k);
        let label = item.map_or(rest.as_str(), |i| i.shown());
        let (x, lean) = bend(k);
        let (x, y) = (NAME + PICTURE / 2.0 + x * STEP, a.h - STEP * (k as f32 + 0.5));
        let wide = ui.p.measure(label, 12.5, 500).min(NAME - 40.0).ceil() + 24.0;
        let flat = rect(x - PICTURE / 2.0 - APART - wide, y - STEP / 2.0, wide + APART + PICTURE, STEP);
        // The box around it once it is turned.
        let (sin, cos) = lean.sin_cos();
        let (left, right, half) = (flat.x - x, flat.right() - x, PICTURE / 2.0);
        let (x0, x1) = (left * cos - half * sin, right * cos + half * sin);
        let (y0, y1) = (left * sin - half * cos, right * sin + half * cos);
        let r = rect(x + x0 - 1.0, y + y0 - 1.0, x1 - x0 + 2.0, y1 - y0 + 2.0);
        let folder = item.filter(|i| i.folder()).map(|_| st.cfg.bar.look == Icons::Clear);
        let pic = item.map(|i| (if i.folder() { None } else { st.icon(&picture(i)) }, matches!(i.kind, Kind::Image | Kind::Video)));
        let id = item.map_or("open:".into(), |i| i.path.clone());
        let draw = Drawn::Fan { pic, label: label.into(), dark: ui.c.dark, lean, middle: (x - r.x, y - r.y), wide, folder };
        ui.out.sprites.push(Sprite { key: id.clone(), r, draw, magnify: false });
        let s = ui.spot(r, label, 12.0, item.map_or(Act::Url(dir.into()), |i| does(key, i)));
        (s.glow, s.pic, s.askew) = (None, Some(id), Some((flat, (x, y), lean)));
        if let Some(i) = item {
            s.alt = Act::Open(What::Menu(Menu::File(i.path.clone())));
            s.file = Some(i.path.clone());
        }
    }
}
/// One of a fan: its picture around `(x, y)`, and the name on a dark pill to the left of it.
#[allow(clippy::type_complexity)]
pub fn blade(p: &rancor_compose::Painter, (x, y): (f32, f32), wide: f32, pic: Option<&(Option<std::rc::Rc<rancor_compose::Bitmap>>, bool)>, folder: Option<bool>, label: &str, dark: bool) {
    let q = rect(x - PICTURE / 2.0, y - PICTURE / 2.0, PICTURE, PICTURE);
    let pill = rect(q.x - APART - wide, y - 13.0, wide, 26.0);
    let (back, line, ink) = if dark { (rgb(0x37373a).alpha(0.84), Color::WHITE.alpha(0.1), rgb(0xf2f2f4)) } else { (rgb(0xf4f4f6).alpha(0.9), Color::WHITE.alpha(0.6), rgb(0x1b1b1d)) };
    p.fill(pill, 13.0, back);
    p.stroke(pill.inset(0.5, 0.5), 12.5, 1.0, line);
    p.text(label, pill.inset(11.0, 0.0), Ui::style(12.5, 500, ink, rancor_compose::Align::Center));
    if let Some(clear) = folder {
        return super::mac::folder(p, q, ' ', clear, &[], 0.0);
    }
    match pic {
        None => {
            p.circle(x, y, 20.0, back);
            p.stroke(q.center(40.0, 40.0).inset(0.5, 0.5), 19.5, 1.0, line);
            let ink = if dark { "#d8d8dc" } else { "#3a3a3e" };
            let arrow = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="{ink}" d="M14 4.6 22.4 11.6 14 18.6V14.6C8.4 14.5 4.4 16.2 1.8 20 2.6 13.4 7 8.9 14 8.6Z"/></svg>"##
            );
            let _ = p.svg(arrow.as_bytes(), q.center(21.0, 21.0));
        }
        Some((Some(b), true)) => {
            let k = (q.w / b.w as f32).min(q.h / b.h as f32);
            p.image(b, q.center(b.w as f32 * k, b.h as f32 * k), 4.0, 1.0);
        }
        Some((Some(b), _)) => p.image_fit(b, q, 1.0),
        Some((None, _)) => p.fill(q.inset(6.0, 4.0), 6.0, back),
    }
}
