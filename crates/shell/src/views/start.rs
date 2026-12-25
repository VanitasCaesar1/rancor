//! Start and search are one panel: typing turns the first into the second.
use crate::search::ENTER;
use crate::state::*;
use crate::ui::*;
use rancor_core::i18n::tr;
use rancor_core::{rect, Rect};

const PAD: f32 = 18.0;
const COLS: usize = 6;
const TILE: f32 = 92.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The pane next to the results: a picture and names, then a line for everything that can be done.
const PICTURE: f32 = 72.0;
const HEAD: f32 = 16.0 + PICTURE + 10.0 + 24.0 + 20.0 + 12.0 + 16.0;
const LINE: f32 = 35.0;

/// What is pinned in Start: the user's choice, or else the taskbar's pins.
pub fn pinned(st: &State) -> Vec<String> {
    match &st.cfg.bar.start_pins {
        Some(p) => p.clone(),
        None => st.pins().to_vec(),
    }
}
/// The apps listed below the pins.
fn listed(st: &State) -> &[rancor_platform::apps::App] {
    if st.cfg.search.all_apps {
        &st.apps
    } else {
        &[]
    }
}
/// The pictures Start opens with, so that they can be there before it is opened.
pub fn pictures(st: &State) -> Vec<String> {
    let key = |id: &str| st.cfg.bar.icons.get(id).cloned().unwrap_or(id.into());
    let mut v: Vec<String> = pinned(st).iter().map(|id| key(id)).collect();
    v.extend(listed(st).iter().take(COLS * 3).map(|a| key(&a.id)));
    v.retain(|k| !st.icons.borrow().contains_key(k));
    v
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(HEAD + 4.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().take(ROWS).map(|h| HEAD + (1 + h.more.len()) as f32 * LINE).fold(list, f32::max);
        return (800.0f32.min(ctx.w - 24.0), (PAD + 44.0 + 10.0 + list + 12.0 + 22.0 + PAD).min(ctx.h - 24.0));
    }
    let pins = pinned(st).len().div_ceil(COLS).clamp(1, 3) as f32;
    let recent = if st.cfg.search.recent { st.recent.len().min(6).div_ceil(2) as f32 } else { 0.0 };
    // Pins, recent files and the beginning of all apps, so that it is clear there is more below.
    let apps = if listed(st).is_empty() { 0.0 } else { 34.0 + 2.4 * TILE };
    let list = 30.0 + pins * TILE + if recent > 0.0 { 34.0 + recent * 48.0 } else { 0.0 } + apps;
    (640.0, (PAD + 44.0 + 10.0 + list + 10.0 + 40.0 + PAD).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    field(ui, a.cut_top(44.0));
    a.cut_top(10.0);
    if searching(st) {
        return results(ui, a);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    let list = 30.0
        + pinned(st).len().div_ceil(COLS).max(1) as f32 * TILE
        + if recent(st) > 0 { 34.0 + recent(st).div_ceil(2) as f32 * 48.0 } else { 0.0 }
        + if listed(st).is_empty() { 0.0 } else { 34.0 + listed(st).len().div_ceil(COLS) as f32 * TILE };
    ui.out.body = Some((a, list));

    let me = foot.cut_left(260.0);
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    ui.p.fill(pic, 15.0, c.accent);
    let name = if st.user.is_empty() { &st.cfg.general.name } else { &st.user };
    let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
    ui.center(&initial, pic, 13.5, 600, c.on_accent);
    ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        let b = foot.cut_right(40.0);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
/// Where the typing goes. Without a box: all of the panel answers to it.
fn field(ui: &mut Ui, r: Rect) {
    let hint = tr("Search apps, files and the web");
    let s = ui.spot(r, hint, 14.0, Act::Field(Field::Search));
    s.role = Role::Field;
    s.glow = None;
    let mut a = r.inset(10.0, 0.0);
    let mut end = a.cut_right(40.0);
    let q = end.center(40.0, 28.0);
    cap(ui, &mut end, "esc");
    ui.spot(q, tr("Close"), 9.0, Act::Close);
    ui.p.icon(g::SEARCH, a.cut_left(32.0).center(32.0, 32.0), 18.0, ui.c.dim);
    a.cut_left(12.0);
    a.cut_right(8.0);
    ui.edit(a, Field::Search, hint, 18.0);
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn tile(ui: &mut Ui, r: Rect, id: &str) {
    let name = ui.st.app_name(id);
    let q = r.inset(4.0, 3.0);
    ui.spot(q, &name, 16.0, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    let key = ui.st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    ui.picture(&IconRef::App(key.into()), rect(q.cx() - 20.0, q.y + 12.0, 40.0, 40.0));
    ui.center(&name, rect(q.x + 5.0, q.bottom() - 28.0, q.w - 10.0, 20.0), 12.0, 400, ui.c.text);
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    ui.text(tr("Pinned"), a.cut_top(30.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    let pins = pinned(st);
    if pins.is_empty() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(TILE).inset(6.0, 0.0), 13.0, 400, c.faint);
    }
    for row in pins.chunks(COLS) {
        for (id, r) in row.iter().zip(a.cut_top(TILE).columns(COLS, 0.0)) {
            tile(ui, r, id);
        }
    }
    if recent(st) > 0 {
        ui.text(tr("Recent"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        for row in st.recent[..recent(st)].chunks(2) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(48.0).columns(2, 6.0)) {
                r = r.inset(2.0, 2.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
    // The list takes a moment after the start.
    if !listed(st).is_empty() {
        ui.text(tr("All apps"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    }
    for row in listed(st).chunks(COLS) {
        for (app, r) in row.iter().zip(a.cut_top(TILE).columns(COLS, 0.0)) {
            tile(ui, r, &app.id);
        }
    }
}

/// A key as it looks on the keyboard, at the right end of `r`.
fn cap(ui: &mut Ui, r: &mut Rect, key: &str) {
    let enter = key == ENTER;
    let w = if enter { 26.0 } else { (ui.p.measure(key, 11.0, 600) + 13.0).max(22.0) };
    let k = r.cut_right(w).center(w, 22.0);
    ui.p.fill(k, 7.0, ui.c.track);
    if enter {
        ui.p.icon(g::ENTER, k, 11.0, ui.c.dim);
    } else {
        ui.center(key, k, 11.0, 600, ui.c.dim);
    }
    r.cut_right(4.0);
}
/// The picture of a result. A plain sign gets a tile, so that it carries as much weight as an app's icon.
fn face(ui: &Ui, i: &IconRef, r: Rect) {
    if let IconRef::Glyph(gl) = i {
        ui.pane(r, r.h * 0.28, ui.c.track);
        ui.p.icon(*gl, r, r.h * 0.5, ui.c.text);
    } else {
        ui.picture(i, r);
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(22.0);
    for (keys, what) in [(&["↑", "↓"][..], tr("Move")), (&[ENTER][..], tr("Choose"))] {
        for key in keys {
            let mut k = foot.cut_left(30.0);
            cap(ui, &mut k, key);
        }
        foot.cut_left(4.0);
        let w = ui.p.measure(what, 12.0, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 12.0, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.41);
    a.cut_right(12.0);
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        let on = i == st.selected;
        let q = a.cut_top(ROW).inset(0.0, 1.0);
        if on {
            ui.out.choice = Some((q, 14.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 14.0, Act::Result(i));
        s.role = Role::Radio(on);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        face(ui, &h.icon, r.cut_left(32.0).center(32.0, 32.0));
        r.cut_left(12.0);
        if on {
            cap(ui, &mut r, ENTER);
            r.cut_right(4.0);
            let verb = crate::search::verb(h);
            let w = ui.p.measure(verb, 12.0, 400) + 2.0;
            ui.right(verb, r.cut_right(w), 12.0, 400, c.dim);
            r.cut_right(8.0);
        }
        ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
        ui.text(if h.sub.is_empty() { h.kind } else { &h.sub }, rect(r.x, r.y + 24.0, r.w, 17.0), 12.0, 400, c.dim);
    }
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(10.0, 16.0);
    let pic = side.cut_top(PICTURE);
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(116.0, PICTURE)),
        i => face(ui, i, pic.center(60.0, 60.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0).inset(6.0, 0.0), 16.5, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0).inset(6.0, 0.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    let open = (g::WINDOW, crate::search::verb(h), Act::Result(st.selected));
    for (n, (gl, l, act)) in std::iter::once(&open).chain(&h.more).enumerate() {
        if side.h < LINE {
            break;
        }
        let q = side.cut_top(LINE).inset(0.0, 1.0);
        ui.spot(q, l, 11.0, act.clone());
        let mut r = q.inset(10.0, 0.0);
        let bad = *gl == g::DELETE;
        ui.p.icon(*gl, r.cut_left(18.0), 14.5, if bad { c.bad } else { c.dim });
        r.cut_left(11.0);
        r.w += 6.0;
        let keys = if n == 0 { &[ENTER][..] } else { crate::search::keys(*gl, act) };
        for key in keys.iter().rev() {
            cap(ui, &mut r, key);
        }
        ui.text(l, r, 13.0, 500, if bad { c.bad } else { c.text });
    }
}
