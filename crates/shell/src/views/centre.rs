//! The Notification Centre, under the clock of the menu bar: what programs had to say, sorted by who said it, and below
//! that small widgets, which everybody puts together for themselves.
use super::bar::{degrees, sky_glyph, utc};
use super::home;
use crate::layout::MENU_H;
use crate::state::*;
use crate::ui::*;
use rancor_compose::painter::Shared;
use rancor_compose::{Align, TextStyle};
use rancor_core::color::{rgb, Color};
use rancor_core::config::{Island, Piece};
use rancor_core::date::{minutes, span};
use rancor_core::i18n::{capital, long_date, tr, weekday_short};
use rancor_core::{rect, Rect};
use rancor_platform::notify::Note;
use std::rc::Rc;

const W: f32 = 388.0;
const PAD: f32 = 14.0;
const HEAD: f32 = 42.0;
const GAP: f32 = 10.0;
/// A small widget is as high as it is wide.
const SMALL: f32 = (W - PAD * 2.0 - GAP) / 2.0;
/// How far each of the others looks out from under the first.
const PEEK: f32 = 6.0;
const TODOS: usize = 6;

/// What stands in the list, from the top.
#[derive(Clone, Debug, PartialEq)]
enum Block {
    Quiet,
    Denied,
    /// All of one program, folded: the newest, and how many there are.
    Pile(usize, usize),
    /// The name of a program whose notifications are spread out.
    Name(usize),
    One(usize),
    Widget(Piece),
    Edit,
    /// Widgets that could be added.
    More(Piece),
}

/// Who a notification is from.
pub fn sender(n: &Note) -> &str {
    if n.aumid.is_empty() {
        &n.app
    } else {
        &n.aumid
    }
}
/// The notifications by program, the one with the newest first.
fn groups(st: &State) -> Vec<Vec<usize>> {
    let mut v: Vec<Vec<usize>> = vec![];
    for (i, n) in st.notes.iter().enumerate() {
        match v.iter_mut().find(|g| sender(&st.notes[g[0]]) == sender(n)) {
            Some(g) => g.push(i),
            None => v.push(vec![i]),
        }
    }
    v
}
pub fn label(p: Piece) -> (char, &'static str) {
    match p {
        Piece::Music => (g::MUSIC, tr("Music")),
        Piece::Calendar => (g::CALENDAR, tr("Calendar")),
        Piece::Weather => (g::WEATHER, tr("Weather")),
        Piece::Batteries => (g::BATTERY[8], tr("Batteries")),
        Piece::World => (g::GLOBE, tr("World clock")),
        Piece::Screen => (g::SCREEN, tr("Screen time")),
        Piece::Todo => (g::TODO, tr("To do")),
        Piece::Copied => (g::STASH, tr("What you copied")),
        Piece::Timer => (g::TIMER, tr("Timer")),
    }
}
fn small(p: Piece) -> bool {
    matches!(p, Piece::Batteries | Piece::World | Piece::Screen | Piece::Copied)
}
fn height(st: &State, p: Piece) -> f32 {
    match p {
        Piece::Music => home::MEDIA,
        Piece::Timer => home::TIMER,
        Piece::Calendar => home::calendar_height(st, agenda(st)),
        Piece::Weather if st.weather.is_none() => 60.0,
        Piece::Weather => 158.0,
        Piece::Todo => 42.0 + st.todos.len().min(TODOS) as f32 * 32.0 + 44.0,
        _ => SMALL,
    }
}
/// How large it is on the desktop.
pub fn piece_size(st: &State, p: Piece) -> (f32, f32) {
    let w = if small(p) { SMALL } else { W - PAD * 2.0 };
    (w, height(st, p))
}
pub fn piece(ui: &mut Ui, p: Piece) {
    let r = ui.p.area();
    widget(ui, r, p)
}
fn agenda(st: &State) -> usize {
    st.agenda(st.day).len().clamp(1, 5)
}
fn note_height(sh: &Shared, n: &Note) -> f32 {
    let body = n.body.replace('\n', " ");
    let wide = W - PAD * 2.0 - 12.0 - 34.0 - 10.0 - 34.0;
    if body.is_empty() {
        50.0
    } else if sh.measure(&body, 12.0, 400, None).0 <= wide {
        54.0
    } else {
        70.0
    }
}

/// Where everything goes, in a list as wide as this, and how long the list is.
fn plan(st: &State, sh: &Shared) -> (Vec<(Rect, Block)>, f32) {
    let w = W - PAD * 2.0;
    let mut out = vec![];
    let mut y = 0.0;
    let mut add = |y: &mut f32, h: f32, gap: f32, b: Block| {
        out.push((rect(0.0, *y, w, h), b));
        *y += h + gap;
    };
    if st.notes_denied {
        add(&mut y, 60.0, GAP, Block::Denied);
    } else if st.notes.is_empty() {
        add(&mut y, 26.0, 8.0, Block::Quiet);
    }
    for g in groups(st) {
        let first = &st.notes[g[0]];
        if g.len() > 1 && !st.spread.contains(sender(first)) {
            add(&mut y, note_height(sh, first) + PEEK * (g.len() - 1).min(2) as f32, GAP, Block::Pile(g[0], g.len()));
            continue;
        }
        if g.len() > 1 {
            add(&mut y, 28.0, 4.0, Block::Name(g[0]));
        }
        for i in g {
            add(&mut y, note_height(sh, &st.notes[i]), 8.0, Block::One(i));
        }
        y += GAP - 8.0;
    }
    if !st.notes.is_empty() {
        y += 4.0;
    }
    // Two small ones stand next to each other, even if a wide one comes between them in the order.
    let mut hole: Option<Rect> = None;
    for p in &st.cfg.centre.widgets {
        if *p == Piece::Music && st.track.is_none() && !st.arranging {
            continue;
        }
        let r = if !small(*p) {
            rect(0.0, y, w, height(st, *p))
        } else if let Some(h) = hole.take() {
            out.push((h, Block::Widget(*p)));
            continue;
        } else {
            hole = Some(rect(SMALL + GAP, y, SMALL, SMALL));
            rect(0.0, y, SMALL, SMALL)
        };
        y += r.h + GAP;
        out.push((r, Block::Widget(*p)));
    }
    if st.arranging {
        y += 4.0;
        for (i, p) in Piece::ALL.iter().filter(|p| !st.cfg.centre.widgets.contains(p)).enumerate() {
            let left = i % 2 == 0;
            if left {
                y += 48.0;
            }
            out.push((rect(if left { 0.0 } else { SMALL + GAP }, y - 48.0, SMALL, 40.0), Block::More(*p)));
        }
    }
    out.push((rect(w / 2.0 - 80.0, y, 160.0, 30.0), Block::Edit));
    (out, y + 30.0)
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let h = PAD * 2.0 + HEAD + plan(st, sh).1;
    (W, h.min(ctx.h - MENU_H - 7.0 - 10.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(HEAD);
    let b = head.cut_right(34.0);
    ui.icon_button(rect(b.x, b.y, 32.0, 32.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    let b = head.cut_right(36.0);
    let q = rect(b.x, b.y, 32.0, 32.0);
    let quiet = st.cfg.alerts.do_not_disturb;
    if quiet {
        ui.p.fill(q, 16.0, c.accent);
        ui.p.icon(g::MOON, q, 14.0, c.on_accent);
        ui.spot(q, tr("Do not disturb"), 16.0, Act::Set(Rc::new(|c| c.alerts.do_not_disturb = false))).role = Role::Toggle(true);
    } else {
        ui.icon_button(q, g::MOON, tr("Do not disturb"), Act::Set(Rc::new(|c| c.alerts.do_not_disturb = true))).role = Role::Toggle(false);
    }
    if !st.notes.is_empty() {
        let b = head.cut_right(36.0);
        ui.icon_button(rect(b.x, b.y, 32.0, 32.0), g::DELETE, tr("Clear everything"), Act::NotesClear).tip = Some(tr("Clear all notifications").into());
    }
    ui.text(&capital(&long_date(st.today())), rect(head.x + 4.0, head.y, head.w - 8.0, 32.0), 16.0, 600, c.text);
    let total = plan(st, ui.p.shared()).1;
    ui.out.body = Some((a, total));
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let (blocks, _) = plan(st, ui.p.shared());
    for (r, b) in blocks {
        match b {
            Block::Quiet => ui.center(tr("No notifications"), r, 12.5, 400, ui.c.faint),
            Block::Denied => {
                ui.card(r);
                let mut a = r.inset(14.0, 0.0);
                ui.button(a.cut_right(120.0).center(120.0, 30.0), None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
                a.cut_right(10.0);
                ui.para(tr("Windows is not sharing notifications"), rect(a.x, r.y + 13.0, a.w, 36.0), 12.5, ui.c.text);
            }
            Block::Name(i) => {
                let mut a = r.inset(4.0, 0.0);
                let who = sender(&st.notes[i]).to_string();
                ui.icon_button(a.cut_right(28.0).center(26.0, 26.0), g::CLOSE, tr("Clear these"), Act::NotesOf(who.clone()));
                ui.button(a.cut_right(92.0).center(88.0, 24.0), None, tr("Show less"), Kind::Quiet, Act::Spread(who));
                ui.text(&st.notes[i].app, a, 13.5, 600, ui.c.text);
            }
            Block::One(i) => note(ui, r, i, 1),
            Block::Pile(i, n) => note(ui, r, i, n),
            Block::Widget(p) => {
                let before = ui.out.spots.len();
                widget(ui, r, p);
                if st.arranging {
                    // While it is put in order nothing in it can be pressed.
                    ui.out.spots.truncate(before);
                    arrange(ui, r, p);
                }
            }
            Block::More(p) => {
                let (glyph, name) = label(p);
                let c = ui.c;
                ui.p.stroke(r.inset(0.5, 0.5), 14.0, 1.0, c.line);
                let mut a = r.inset(12.0, 0.0);
                ui.p.icon(glyph, a.cut_left(16.0), 14.0, c.dim);
                a.cut_left(9.0);
                let plus = a.cut_right(20.0).center(20.0, 20.0);
                ui.p.circle(plus.cx(), plus.cy(), 10.0, c.good);
                ui.p.icon(g::ADD, plus, 10.0, Color::WHITE);
                ui.text(name, a, 12.5, 400, c.text);
                ui.spot(r, &format!("{}: {name}", tr("Add")), 14.0, Act::Set(Rc::new(move |c| c.centre.widgets.push(p))));
            }
            Block::Edit => {
                ui.button(r, None, if st.arranging { tr("Done") } else { tr("Edit widgets") }, Kind::Normal, Act::Arranging);
            }
        }
    }
}

/// One notification, or the first of several with the others looking out below.
fn note(ui: &mut Ui, r: Rect, i: usize, count: usize) {
    let (st, c) = (ui.st, ui.c);
    let n = &st.notes[i];
    let under = (count - 1).min(2);
    let card = rect(r.x, r.y, r.w, r.h - PEEK * under as f32);
    for k in (1..=under).rev() {
        let d = k as f32;
        // Only the lower edge of it is there to be seen; the glass shines through all of them.
        let q = rect(card.x + d * 9.0, card.bottom() - 16.0 + d * PEEK, card.w - d * 18.0, 16.0);
        ui.p.clip(rect(q.x, card.bottom() + (d - 1.0) * PEEK, q.w, PEEK));
        ui.p.fill(q, 13.0, c.card.alpha(c.card.a * (1.0 - 0.3 * d)));
        ui.p.unclip();
    }
    ui.card(card);
    let what = format!("{}: {}. {}", n.app, n.title, n.body);
    let act = if count > 1 { Act::Spread(sender(n).into()) } else { Act::NoteOpen(n.id) };
    ui.spot(card, &if count > 1 { format!("{what} (+{})", count - 1) } else { what }, 18.0, act);
    let mut a = card.inset(12.0, 0.0);
    ui.sender(n, a.cut_left(34.0).center(34.0, 34.0));
    a.cut_left(10.0);
    let gone = if count > 1 { Act::NotesOf(sender(n).into()) } else { Act::NoteDismiss(n.id) };
    ui.icon_button(rect(card.right() - 32.0, card.y + 5.0, 26.0, 26.0), g::CLOSE, tr("Dismiss"), gone);
    let top = rect(a.x, card.y + 9.0, card.right() - 36.0 - a.x, 18.0);
    let time = home::ago(st, n.at);
    let w = ui.p.measure(&time, 11.5, 400) + 8.0;
    ui.right(&time, top, 11.5, 400, c.faint);
    ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(top.x, top.y, top.w - w, top.h), 13.0, 600, c.text);
    if !n.body.is_empty() {
        let two = card.h > 60.0;
        let mut b = rect(a.x, card.y + 28.0, card.right() - 14.0 - a.x, if two { 34.0 } else { 18.0 });
        if count > 1 {
            let more = format!("+{}", count - 1);
            let w = ui.p.measure(&more, 11.0, 600) + 12.0;
            let q = rect(b.right() - w, card.bottom() - 25.0, w, 17.0);
            ui.p.fill(q, 8.5, c.track);
            ui.center(&more, q, 11.0, 600, c.dim);
            b.w -= w + 6.0;
        }
        ui.p.text(&n.body.replace('\n', " "), b, TextStyle { size: 12.0, weight: 400, align: Align::Left, color: c.dim, wrap: two });
    }
}

/// The buttons over a widget while they are put in order.
fn arrange(ui: &mut Ui, r: Rect, p: Piece) {
    let c = ui.c;
    let list = &ui.st.cfg.centre.widgets;
    let at = list.iter().position(|x| *x == p).unwrap_or(0);
    let last = list.len() - 1;
    ui.p.fill(r, 18.0, if c.dark { Color::BLACK.alpha(0.28) } else { Color::WHITE.alpha(0.4) });
    let ink = |ui: &mut Ui, q: Rect, glyph: char, name: &str, back: Color, act: Act| {
        ui.p.circle(q.cx(), q.cy(), 13.0, back);
        ui.p.icon(glyph, q, 11.0, Color::WHITE);
        ui.spot(q, &format!("{name}: {}", label(p).1), 13.0, act);
    };
    let grey = rgb(0x6b6b70);
    ink(ui, rect(r.x + 8.0, r.y + 8.0, 26.0, 26.0), g::CLOSE, tr("Remove"), c.bad, Act::Set(Rc::new(move |c| c.centre.widgets.retain(|x| *x != p))));
    let step = move |by: isize| {
        Act::Set(Rc::new(move |c| {
            let v = &mut c.centre.widgets;
            if let Some(i) = v.iter().position(|x| *x == p) {
                let to = i as isize + by;
                if (0..v.len() as isize).contains(&to) {
                    v.swap(i, to as usize);
                }
            }
        }))
    };
    if at < last {
        ink(ui, rect(r.right() - 34.0, r.y + 8.0, 26.0, 26.0), g::DOWN, tr("Further down"), grey, step(1));
    }
    if at > 0 {
        ink(ui, rect(r.right() - 34.0 - if at < last { 32.0 } else { 0.0 }, r.y + 8.0, 26.0, 26.0), g::UP, tr("Further up"), grey, step(-1));
    }
}

fn widget(ui: &mut Ui, r: Rect, p: Piece) {
    match p {
        Piece::Music if ui.st.track.is_none() => {
            ui.card(r);
            ui.center(tr("Nothing is playing"), r, 13.0, 400, ui.c.dim);
        }
        Piece::Music => home::media(ui, r),
        Piece::Timer => home::timer(ui, r),
        Piece::Calendar => home::calendar(ui, r, agenda(ui.st)),
        Piece::Weather => weather(ui, r),
        Piece::Batteries => batteries(ui, r),
        Piece::World => world(ui, r),
        Piece::Screen => screen(ui, r),
        Piece::Todo => todo(ui, r),
        Piece::Copied => copied(ui, r),
    }
}
/// The name of a widget in its upper left corner.
fn name(ui: &mut Ui, a: &mut Rect, p: Piece) {
    let (glyph, label) = label(p);
    let mut h = a.cut_top(18.0);
    ui.p.icon(glyph, h.cut_left(14.0), 12.0, ui.c.dim);
    h.cut_left(6.0);
    ui.text(label, h, 12.0, 400, ui.c.dim);
}

fn weather(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else {
        ui.card(r);
        let mut a = r.inset(14.0, 0.0);
        ui.button(a.cut_right(120.0).center(120.0, 30.0), None, tr("Choose a town"), Kind::Normal, Act::Open(What::Settings(Page::Feeds)));
        ui.text(tr("Weather"), a, 13.0, 600, c.text);
        return;
    };
    // The colour of the sky, however faint.
    let sky = if w.day { rgb(0x3f8efc) } else { rgb(0x3a3f8f) };
    ui.pane(r, 18.0, c.card);
    ui.p.fill_gradient(r, 18.0, &[(0.0, sky.alpha(0.42)), (1.0, sky.alpha(0.12))], false);
    ui.spot(r, tr("Weather"), 18.0, Act::Open(What::Weather));
    let mut a = r.inset(14.0, 11.0);
    let mut top = a.cut_top(56.0);
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut right = top.cut_right(130.0);
    ui.p.text(sky_glyph(w.sky, w.day), right.cut_top(20.0), Ui::style(17.0, 400, c.text, Align::Right));
    ui.right(super::widgets::sky_name(w.sky), right.cut_top(17.0), 12.0, 600, c.text);
    if let Some((_, lo, hi, _)) = w.days.first() {
        ui.right(&format!("↑ {}  ↓ {}", degrees(st, *hi), degrees(st, *lo)), right.cut_top(16.0), 12.0, 400, c.dim);
    }
    ui.text(town, top.cut_top(18.0), 13.5, 600, c.text);
    ui.text(&degrees(st, w.temp), top, 32.0, 400, c.text);
    a.cut_top(10.0);
    for (r, (h, t, s, _)) in a.columns(6, 0.0).into_iter().zip(&w.hours) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x - 4.0, r.y, r.w + 8.0, 15.0), 10.5, 400, c.dim);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 22.0), Ui::style(16.0, 400, c.text, Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 17.0), 12.5, 600, c.text);
    }
}

fn batteries(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    ui.spot(r, tr("Batteries"), 18.0, Act::Open(What::Settings(Page::Power)));
    let mut all: Vec<(char, String, u8, bool)> = st.battery.iter().map(|b| (g::LAPTOP, tr("This PC").to_string(), b.percent, b.plugged)).collect();
    all.extend(st.phone.battery.map(|v| (g::PHONE, st.phone.called(), v, false)));
    all.extend(st.net.devices.iter().filter(|d| d.connected).filter_map(|d| Some((g::HEADPHONES, d.name.clone(), d.battery?, false))));
    let mut a = r.inset(13.0, 12.0);
    if all.is_empty() {
        name(ui, &mut a, Piece::Batteries);
        return ui.center(tr("Nothing with a battery"), a, 12.0, 400, c.faint);
    }
    // One is large with its number below, up to four share the room.
    let ink = |v: u8, plugged: bool| {
        if plugged || v > 20 {
            c.good
        } else {
            c.bad
        }
    };
    if let [(glyph, label, v, plugged)] = &all[..] {
        name(ui, &mut a, Piece::Batteries);
        ui.p.ring(a.cx(), a.y + 48.0, 33.0, 6.5, *v as f32 / 100.0, ink(*v, *plugged), c.track);
        ui.p.icon(if *plugged { g::BOLT } else { *glyph }, rect(a.cx() - 15.0, a.y + 33.0, 30.0, 30.0), 21.0, c.text);
        ui.center(&format!("{v}%"), rect(a.x, a.bottom() - 34.0, a.w, 20.0), 15.0, 600, c.text);
        ui.center(label, rect(a.x, a.bottom() - 15.0, a.w, 15.0), 11.0, 400, c.dim);
        return;
    }
    if all.len() == 2 {
        name(ui, &mut a, Piece::Batteries);
        a.cut_top(6.0);
        for (glyph, label, v, plugged) in &all {
            let mut q = a.cut_top(60.0);
            let o = q.cut_left(48.0);
            ui.p.ring(o.cx(), o.cy(), 20.0, 4.5, *v as f32 / 100.0, ink(*v, *plugged), c.track);
            ui.p.icon(if *plugged { g::BOLT } else { *glyph }, o.center(20.0, 20.0), 15.0, c.text);
            q.cut_left(9.0);
            ui.text(&format!("{v}%"), rect(q.x, q.cy() - 19.0, q.w, 20.0), 15.0, 600, c.text);
            ui.text(label, rect(q.x, q.cy() + 1.0, q.w, 16.0), 11.5, 400, c.dim);
        }
        return;
    }
    let (w, h) = (a.w / 2.0, a.h / 2.0);
    for (i, (glyph, label, v, plugged)) in all.iter().take(4).enumerate() {
        let q = rect(a.x + (i % 2) as f32 * w, a.y + (i / 2) as f32 * h, w, h);
        ui.p.ring(q.cx(), q.y + 24.0, 21.0, 4.5, *v as f32 / 100.0, ink(*v, *plugged), c.track);
        ui.p.icon(if *plugged { g::BOLT } else { *glyph }, rect(q.cx() - 10.0, q.y + 14.0, 20.0, 20.0), 15.0, c.text);
        ui.center(&format!("{v}%"), rect(q.x, q.y + 50.0, q.w, 15.0), 11.5, 600, c.text);
        let s = ui.spot(q, &format!("{label}: {v}%"), 14.0, Act::Open(What::Settings(Page::Power)));
        s.tip = Some(label.clone());
    }
}

/// A clock with hands for the other city.
fn world(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    ui.spot(r, tr("World clock"), 18.0, Act::Open(What::Settings(Page::Feeds)));
    let zone = &st.cfg.feeds.world;
    let Some(there) = rancor_platform::zone::local(zone, utc(st)) else {
        let mut a = r.inset(13.0, 12.0);
        name(ui, &mut a, Piece::World);
        return ui.center(tr("Choose a city"), a, 12.5, 400, c.dim);
    };
    let m = minutes(there);
    let day = (6 * 60..20 * 60).contains(&m);
    let (x, y, big) = (r.cx(), r.y + 66.0, 52.0);
    let (face, ink) = if day { (Color::WHITE, rgb(0x1c1c1e)) } else { (rgb(0x1c1c1e), Color::WHITE) };
    ui.p.circle(x, y, big, face);
    let at = |turn: f32, far: f32| {
        let t = turn * std::f32::consts::TAU;
        (x + t.sin() * far, y - t.cos() * far)
    };
    for i in 0..60 {
        let t = i as f32 / 60.0;
        let hour = i % 5 == 0;
        ui.p.line(at(t, big - if hour { 9.0 } else { 6.0 }), at(t, big - 4.0), if hour { 1.8 } else { 0.8 }, ink.alpha(if hour { 0.8 } else { 0.35 }));
    }
    let (h, min) = ((m % 720) as f32 / 720.0, (m % 60) as f32 / 60.0);
    for (turn, far, w) in [(h, 25.0, 4.2), (min, 40.0, 3.2)] {
        ui.p.line(at(turn, 0.0), at(turn, 7.0), 1.6, ink);
        ui.p.line(at(turn, 8.0), at(turn, far), w, ink);
    }
    ui.p.circle(x, y, 3.4, rgb(0xff9f0a));
    ui.center(&rancor_platform::zone::city(zone), rect(r.x + 8.0, r.bottom() - 42.0, r.w - 16.0, 17.0), 13.0, 600, c.text);
    let off = (there - rancor_platform::util::local_now()) as f32 / 3600.0;
    let off = (off * 4.0).round() / 4.0;
    let words = format!("{}, {}{} h", st.clock(m), if off < 0.0 { "−" } else { "+" }, off.abs());
    ui.center(&words, rect(r.x + 8.0, r.bottom() - 25.0, r.w - 16.0, 15.0), 11.5, 400, c.dim);
}

fn screen(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let today = st.today();
    ui.spot(r, &format!("{}: {}", tr("Screen time"), span(st.screen.total(today))), 18.0, Act::Open(What::Widget(Island::ScreenTime)));
    let mut a = r.inset(13.0, 12.0);
    name(ui, &mut a, Piece::Screen);
    a.cut_top(3.0);
    ui.text(&span(st.screen.total(today)), a.cut_top(28.0), 21.0, 600, c.text);
    a.cut_top(8.0);
    let first = today.week_start(st.cfg.general.week_starts_monday);
    let max = (0..7).map(|i| st.screen.total(first.add(i))).max().unwrap_or(0).max(3600) as f32;
    let names = a.cut_bottom(15.0);
    a.cut_bottom(3.0);
    for (i, (q, n)) in a.columns(7, 5.0).into_iter().zip(names.columns(7, 5.0)).enumerate() {
        let d = first.add(i as i64);
        let h = (q.h * st.screen.total(d) as f32 / max).max(3.0);
        ui.p.fill(rect(q.x, q.bottom() - h, q.w, h), 3.5, if d == today { c.accent } else { c.accent.alpha(0.36) });
        let letter: String = weekday_short(d.weekday()).chars().take(1).collect::<String>().to_uppercase();
        ui.center(&letter, n, 10.0, if d == today { 600 } else { 400 }, if d == today { c.text } else { c.faint });
    }
}

fn copied(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    ui.spot(r, tr("What you copied"), 18.0, Act::Open(What::Clips));
    let mut a = r.inset(13.0, 12.0);
    name(ui, &mut a, Piece::Copied);
    a.cut_top(7.0);
    if st.stash.items.is_empty() {
        return ui.center(tr("Nothing here yet"), a, 12.0, 400, c.faint);
    }
    for i in st.stash.items.iter().take(3) {
        let row = a.cut_top(39.0);
        let mut q = row;
        ui.spot(row.inset(-5.0, 1.0), &format!("{}: {}", tr("Copy"), super::clips::title(i)), 10.0, Act::StashCopy(i.id));
        super::clips::tile(ui, i, q.cut_left(28.0).center(28.0, 28.0), 8.0);
        q.cut_left(8.0);
        ui.text(&super::clips::title(i), q, 12.5, 400, c.text);
    }
}

fn todo(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut a = r.inset(13.0, 12.0);
    let left = st.todos.iter().filter(|t| !t.done).count();
    let mut h = rect(a.x, a.y, a.w, 18.0);
    name(ui, &mut h, Piece::Todo);
    ui.right(&left.to_string(), rect(a.x, a.y, a.w, 18.0), 12.5, 600, c.dim);
    a.cut_top(24.0);
    // What is still to be done comes first.
    let mut all: Vec<_> = st.todos.iter().enumerate().collect();
    all.sort_by_key(|t| t.1.done);
    for (i, t) in all.into_iter().take(TODOS) {
        let mut q = a.cut_top(32.0);
        ui.spot(q.inset(-6.0, 1.0), &t.text, 10.0, Act::TodoDone(i)).role = Role::Toggle(t.done);
        let b = q.cut_left(18.0).center(17.0, 17.0);
        if t.done {
            ui.p.circle(b.cx(), b.cy(), 8.5, c.accent);
            ui.p.icon(g::CHECK, b, 10.0, c.on_accent);
        } else {
            ui.p.stroke(b, 8.5, 1.5, c.faint);
        }
        q.cut_left(10.0);
        ui.icon_button(q.cut_right(26.0).center(24.0, 24.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
        ui.text(&t.text, q, 13.0, 400, if t.done { c.faint } else { c.text });
    }
    a.cut_top(4.0);
    ui.field(a.cut_top(34.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 13.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rancor_compose::Gfx;
    fn state() -> State {
        let look = rancor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false };
        State::new(Default::default(), look)
    }
    fn note(id: u32, app: &str) -> Note {
        Note { id, app: app.into(), aumid: app.into(), title: "t".into(), body: "b".into(), at: 0, face: None }
    }
    #[test]
    fn notes_of_one_program_lie_on_each_other() {
        let sh = Gfx::fonts().unwrap();
        let mut st = state();
        st.notes = vec![note(3, "mail"), note(2, "chat"), note(1, "mail")];
        let kinds = |st: &State| plan(st, &sh).0.into_iter().map(|b| b.1).filter(|b| matches!(b, Block::Pile(..) | Block::One(_) | Block::Name(_))).collect::<Vec<_>>();
        assert_eq!(kinds(&st), [Block::Pile(0, 2), Block::One(1)]);
        st.spread.insert("mail".into());
        assert_eq!(kinds(&st), [Block::Name(0), Block::One(0), Block::One(2), Block::One(1)]);
    }
    #[test]
    fn nothing_lies_on_anything_else() {
        let sh = Gfx::fonts().unwrap();
        let mut st = state();
        for arranging in [false, true] {
            st.arranging = arranging;
            for skip in 0..Piece::ALL.len() {
                st.cfg.centre.widgets = Piece::ALL.iter().copied().cycle().skip(skip).take(if arranging { 4 } else { 9 }).collect();
                let (v, h) = plan(&st, &sh);
                for (i, a) in v.iter().enumerate() {
                    assert!(a.0.x >= 0.0 && a.0.right() <= W - PAD * 2.0 + 0.1 && a.0.bottom() <= h + 0.1, "{a:?}");
                    assert!(v[i + 1..].iter().all(|b| !a.0.meets(&b.0)), "{a:?} {v:?}");
                }
            }
        }
    }
}
