//! The island in the middle of the menu bar: small while something goes on, and opened.
use super::bar::{battery, doing, music_color, percent, speed, volume_glyph, Flow};
use super::home::ago;
use crate::state::*;
use crate::ui::*;
use rancor_compose::Align;
use rancor_core::color::{rgb, Color};
use rancor_core::config::Live;
use rancor_core::date::{countdown, minutes};
use rancor_core::i18n::{capital, long_date, tr};
use rancor_core::stash::{StashItem, StashKind};
use rancor_core::{rect, Rect};
use std::time::{Duration, Instant};

/// How high it is at rest, and while it says something.
pub const REST: f32 = 24.0;
const NEWS: f32 = 32.0;
/// The same as part of the edge: as high as the menu bar, and as wide as on a MacBook.
const NOTCH: f32 = crate::layout::MENU_H;
const WIDE: f32 = 136.0;
/// Its distance from the upper edge.
pub const TOP: f32 = 2.0;
/// How wide it is with nothing in it. Between two pictures there is as much room.
const IDLE: f32 = 88.0;
fn idle(st: &State) -> f32 {
    if st.notch() {
        WIDE
    } else {
        IDLE
    }
}
/// How far from the middle of the screen the menus and the rest of the bar keep.
pub const REACH: f32 = 96.0;
/// For how long the title of a new song is shown.
pub const NAMED: Duration = Duration::from_millis(4200);
/// As on a phone: what counts down is orange, what arrives is blue.
const AMBER: Color = rgb(0xff9f0a);
const BLUE: Color = rgb(0x0a84ff);
const RED: Color = rgb(0xff453a);
const GREEN: Color = rgb(0x30d158);

pub fn height(st: &State) -> f32 {
    match st.pill() {
        Pill::Toast | Pill::Call => 62.0,
        Pill::Volume | Pill::Phones | Pill::Flash | Pill::Shot | Pill::Code if st.notch() => NEWS + 4.0,
        Pill::Volume | Pill::Phones | Pill::Flash | Pill::Shot | Pill::Code => NEWS,
        _ if st.notch() => NOTCH,
        _ => REST,
    }
}
/// Does the title of the song stand in it now?
fn worded(st: &State) -> bool {
    st.cfg.island.words || st.named.is_some_and(|t| t > Instant::now()) || st.line().is_some()
}
/// What tells one content of it from another.
pub fn key(st: &State) -> String {
    match st.pill() {
        Pill::Media => format!("m{}{}", st.track.as_ref().map_or("", |t| t.title.as_str()), worded(st)),
        Pill::Flash => format!("{:?}", st.flash.as_ref().map(|f| &f.0)),
        Pill::Next(_) => "next".into(),
        p => format!("{p:?}"),
    }
}
/// Something that goes on, as a small sign.
fn sign(ui: &mut Ui, l: Live, r: Rect) {
    let st = ui.st;
    let c = ui.c;
    match l {
        Live::Music => match (&st.cover, &st.track) {
            (Some(k), _) => ui.p.image(&k.1, r, r.h * 0.28, 1.0),
            (None, Some(t)) => ui.picture(&IconRef::App(t.app.clone()), r),
            _ => {}
        },
        Live::Timer => {
            let Some(t) = &st.timer else { return };
            ui.p.ring(r.cx(), r.cy(), r.h * 0.37, r.h * 0.14, t.left().as_secs_f32() / t.total.max(1) as f32, AMBER, AMBER.alpha(0.28));
        }
        Live::Downloads => {
            ui.p.circle(r.cx(), r.cy(), r.h * 0.46, BLUE);
            ui.p.icon(g::DOWNLOAD, r, r.h * 0.5, Color::WHITE);
        }
        Live::Events => ui.p.icon(g::CALENDAR, r, r.h * 0.72, RED),
        Live::Agents => {
            match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r),
                None => ui.p.icon(g::CODE, r, r.h * 0.72, c.text),
            }
            if st.agents.iter().flatten().any(|a| a.phase.waits()) {
                ui.p.circle(r.right() - 1.5, r.y + 1.5, 4.0, Color::BLACK);
                ui.p.circle(r.right() - 1.5, r.y + 1.5, 2.8, AMBER);
            }
        }
        _ => {}
    }
}
/// The small round one.
pub(super) fn second(f: &mut Flow, st: &State) {
    let Some(l) = st.second() else { return };
    let h = f.h;
    f.add(h, |ui, r| {
        let s = if l == Live::Music { h - 8.0 } else { h - 6.0 };
        sign(ui, l, r.center(s, s));
    });
}
pub fn name(l: Live) -> &'static str {
    match l {
        Live::Music => tr("Music"),
        Live::Timer => tr("Timer and focus"),
        Live::Downloads => tr("Downloads"),
        Live::Events => tr("Calendar"),
        Live::Agents => tr("Agents"),
        Live::Power => tr("Charger and battery"),
        Live::Caps => tr("Caps Lock"),
        Live::Privacy => tr("Microphone and camera"),
    }
}

/// Small, with a sign at the left and what changes at the right. `false`: it looks as anywhere else.
pub(super) fn small(f: &mut Flow, st: &State) -> bool {
    let c = f.c;
    let k = f.h - 6.0;
    let short = |f: &Flow, s: &str, most: f32| f.sh.measure(s, 12.5, 600, None).0.ceil().min(most) + 1.0;
    match st.pill() {
        Pill::Idle => f.add(idle(st), |ui, r| using(ui, rect(r.right() - 20.0, r.y, 12.0, r.h))),
        Pill::Media => {
            let Some(t) = &st.track else { return true };
            f.gap(3.5);
            f.add(k, |ui, r| sign(ui, Live::Music, r.center(k, k)));
            if worded(st) {
                f.gap(9.0);
                let line = st.line();
                let w = line.map_or_else(|| short(f, &t.title, 220.0), |l| f.sh.measure(l, 12.5, 600, None).0.ceil().clamp(150.0, 260.0) + 1.0);
                f.add(w, |ui, r| match ui.st.line() {
                    Some(l) => {
                        let full = ui.p.measure(l, 12.5, 600).max(1.0);
                        ui.words("lyrics", r.center(r.w, 18.0), l, Ui::style((12.5 * r.w / full).clamp(9.5, 12.5), 600, c.text, Align::Left));
                    }
                    None if ui.p.measure(&t.title, 12.5, 600) > r.w + 1.0 && ui.st.cfg.look.marquee && ui.st.look.animations => {
                        ui.out.marquee = Some((r.center(r.w, 18.0), t.title.clone(), Ui::style(12.5, 600, c.text, Align::Left)));
                    }
                    None => ui.text(&t.title, r, 12.5, 600, c.text),
                });
                f.gap(9.0);
            } else {
                f.gap(idle(st) - k - 22.0);
            }
            f.add(22.0, |ui, r| {
                if st.on_phone() {
                    // We do not hear it, so there is nothing to dance to.
                    ui.p.icon(g::PHONE, r, 13.0, if t.playing { music_color(st) } else { c.dim });
                } else if t.playing {
                    ui.out.wave = Some((r.center(22.0, 11.0), music_color(st)));
                } else {
                    ui.p.icon(g::PAUSE, r, 10.0, c.dim);
                }
            });
            f.gap(9.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return true };
            f.gap(4.0);
            f.add(k, |ui, r| sign(ui, Live::Timer, r.center(k, k)));
            f.gap(idle(st) - 54.0);
            f.sized(&countdown(t.left().as_secs_f32().ceil() as i64), &countdown(t.total), 12.5, 600, if t.paused.is_some() { c.dim } else { AMBER });
            f.gap(10.0);
        }
        Pill::Loads => {
            f.gap(4.0);
            f.add(k, |ui, r| sign(ui, Live::Downloads, r.center(k, k)));
            f.gap(idle(st) - 62.0);
            f.sized(&bytes(st.loads.iter().map(|l| l.size).sum()), "888 MB", 12.0, 600, BLUE);
            f.gap(10.0);
        }
        Pill::Next(i) => {
            let e = &st.events[i];
            let min = (e.start - st.now + 59) / 60;
            f.gap(5.0);
            f.add(k, |ui, r| sign(ui, Live::Events, r.center(k, k)));
            f.gap(6.0);
            let w = short(f, &e.title, 150.0);
            f.add(w, |ui, r| ui.text(&e.title, r, 12.5, 600, c.text));
            f.gap(9.0);
            f.text(&if min > 0 { format!("{min} min") } else { tr("now").to_string() }, 12.0, 600, RED);
            f.gap(11.0);
        }
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return true };
            let waits = a.phase.waits();
            f.gap(4.0);
            f.add(k, |ui, r| sign(ui, Live::Agents, r.center(k, k)));
            if waits {
                f.gap(7.0);
                let w = short(f, doing(a.phase), 190.0);
                f.add(w, |ui, r| ui.text(doing(a.phase), r, 12.5, 600, AMBER));
            } else {
                f.gap(idle(st) - k - 16.0);
                f.sized(&list.len().to_string(), "8", 12.5, 600, c.text);
            }
            f.gap(11.0);
        }
        Pill::Flash => flash(f, st),
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(13.0);
            f.add(18.0, |ui, r| ui.p.icon(volume_glyph(st), r, 15.0, c.text));
            f.gap(10.0);
            f.add(136.0, |ui, r| line(ui, rect(r.x, r.cy() - 3.0, r.w, 6.0), v, c.text));
            f.gap(10.0);
            f.add(34.0, |ui, r| ui.right(&percent(v), r, 12.5, 600, c.dim));
            f.gap(15.0);
        }
        _ => return false,
    }
    true
}
fn line(ui: &Ui, b: Rect, v: f32, col: Color) {
    ui.p.fill(b, b.h / 2.0, ui.c.track);
    if v > 0.0 {
        ui.p.fill(rect(b.x, b.y, (b.w * v.min(1.0)).max(b.h), b.h), b.h / 2.0, col);
    }
}
/// The dots of the microphone and the camera.
fn using(ui: &Ui, r: Rect) {
    let u = &ui.st.in_use;
    if ui.st.cfg.island.off.contains(&Live::Privacy) {
        return;
    }
    let on = [(!u.camera.is_empty(), GREEN), (!u.microphone.is_empty(), AMBER)];
    if let Some((_, col)) = on.into_iter().find(|o| o.0) {
        ui.p.circle(r.cx(), r.cy(), 3.0, col);
    }
}
/// What has just happened.
fn flash(f: &mut Flow, st: &State) {
    let c = f.c;
    let Some((what, _)) = &st.flash else { return };
    let two = |f: &mut Flow, a: &str, b: &str, col: Color| {
        f.text(a, 13.0, 600, c.text);
        f.gap(26.0);
        f.text(b, 13.0, 600, col);
    };
    match what {
        Flash::Power => {
            let Some(b) = &st.battery else { return };
            let (say, col) = match b.plugged {
                true => (tr("Charging"), GREEN),
                _ if b.percent <= 20 => (tr("Low battery"), RED),
                _ => (tr("On battery"), c.text),
            };
            f.gap(16.0);
            two(f, say, &percent(b.percent as f32 / 100.0), col);
            f.gap(7.0);
            f.add(24.0, |ui, r| battery(ui, r, b));
            f.gap(14.0);
        }
        Flash::Caps(on) => {
            f.gap(15.0);
            f.add(16.0, |ui, r| ui.p.icon(g::CAPS, r, 15.0, if *on { c.text } else { c.faint }));
            f.gap(9.0);
            two(f, tr("Caps Lock"), if *on { tr("On") } else { tr("Off") }, if *on { GREEN } else { c.dim });
            f.gap(17.0);
        }
        Flash::Loaded(path) => {
            f.gap(9.0);
            f.add(20.0, |ui, r| ui.picture(&IconRef::File(path.clone()), r.center(20.0, 20.0)));
            f.gap(9.0);
            let name = path.rsplit('\\').next().unwrap_or(path);
            let w = f.sh.measure(name, 13.0, 600, None).0.ceil().min(210.0) + 1.0;
            f.add(w, |ui, r| ui.text(name, r, 13.0, 600, c.text));
            f.gap(14.0);
            f.add(16.0, |ui, r| ui.p.icon(g::CHECK, r, 13.0, GREEN));
            f.gap(12.0);
        }
        Flash::Phone(level) => {
            f.gap(13.0);
            f.add(16.0, |ui, r| ui.p.icon(g::PHONE, r, 16.0, c.text));
            f.gap(9.0);
            match level {
                Some(v) => {
                    let col = if *v <= 20 { RED } else { GREEN };
                    two(f, &st.phone.called(), &percent(*v as f32 / 100.0), col);
                    f.gap(9.0);
                    f.add(18.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 7.5, 2.8, *v as f32 / 100.0, col, c.track));
                }
                None => two(f, &st.phone.called(), tr("Connected"), c.dim),
            }
            f.gap(14.0);
        }
        Flash::Taken => {
            f.gap(13.0);
            f.add(16.0, |ui, r| ui.p.icon(g::CALL, r, 14.0, GREEN));
            f.gap(9.0);
            f.text(tr("Go on talking on your iPhone"), 13.0, 600, c.text);
            f.gap(16.0);
        }
        Flash::Written(t) => {
            f.gap(13.0);
            f.add(16.0, |ui, r| ui.p.icon(g::PASTE, r, 15.0, c.text));
            f.gap(9.0);
            let t = t.split_whitespace().take(12).collect::<Vec<_>>().join(" ");
            let w = f.sh.measure(&t, 13.0, 600, None).0.ceil().min(210.0) + 1.0;
            f.add(w, |ui, r| ui.text(&t, r, 13.0, 600, c.text));
            f.gap(9.0);
            f.text(tr("Copied"), 12.5, 400, c.dim);
            f.gap(15.0);
        }
        Flash::Using(who, camera) => {
            f.gap(13.0);
            f.add(18.0, |ui, r| ui.p.icon(if *camera { g::CAMERA } else { g::MIC }, r, 15.0, if *camera { GREEN } else { AMBER }));
            f.gap(9.0);
            let name = st.app_name(who);
            let w = f.sh.measure(&name, 13.0, 600, None).0.ceil().min(180.0) + 1.0;
            f.add(w, |ui, r| ui.text(&name, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(if *camera { tr("uses the camera") } else { tr("uses the microphone") }, 12.5, 400, c.dim);
            f.gap(16.0);
        }
    }
}

// Opened: a row of rooms at the top and the chosen one below it.

const PAD: f32 = 14.0;
/// As high as the menu bar it lies in, and a little.
const HEAD: f32 = 37.0;
const GAP: f32 = 8.0;
const BODY: f32 = 148.0;
const LEFT: f32 = 352.0;
const RIGHT: f32 = 236.0;
const CHIP: f32 = 28.0;
/// Where the camera is shown, and where files are let go.
const GLASS: (f32, f32) = (412.0, 232.0);
const DROP: (f32, f32) = (392.0, 112.0);
const TILE: f32 = 99.0;
const MOST: usize = 6;

/// How round it is where it hangs from the edge of the screen.
pub fn radius(h: f32) -> f32 {
    (h * 0.14 + 7.5).clamp(11.0, 28.0)
}
/// Files that were dropped here and stay until they are taken away.
fn kept(st: &State) -> Vec<&StashItem> {
    st.stash.items.iter().filter(|i| i.pinned && matches!(i.kind, StashKind::Files(_))).collect()
}
fn loud(st: &State) -> bool {
    st.volume_until.is_some_and(|t| t > Instant::now())
}
/// Free of the edge it needs a little more room in its corners.
fn free(st: &State) -> f32 {
    if st.notch() {
        0.0
    } else {
        5.0
    }
}
pub fn size(st: &State) -> (f32, f32) {
    let (w, h) = match st.room {
        _ if st.offered => DROP,
        Room::Mirror => GLASS,
        _ => (LEFT + GAP + RIGHT, BODY),
    };
    let f = free(st);
    (w + 2.0 * (PAD + f), HEAD + h + PAD + 2.0 * f)
}
/// What tells one content of it from another.
pub fn room_key(st: &State) -> String {
    let first = st.going().first().copied();
    let song = st.track.as_ref().filter(|_| first == Some(Live::Music)).map_or("", |t| t.title.as_str());
    match st.room {
        _ if st.offered => "drop".into(),
        Room::Home => format!("home{first:?}{song}"),
        r => format!("{r:?}"),
    }
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let whole = ui.p.area();
    let f = free(st);
    // A click beside the buttons does nothing, the right button still offers what to do with it.
    let s = ui.spot(whole, tr("Island"), 0.0, Act::None);
    s.glow = None;
    s.alt = Act::Open(What::Menu(Menu::Live(st.going().first().copied())));
    let mut a = whole.inset(PAD + f, f);
    head(ui, a.cut_top(HEAD));
    a.cut_bottom(PAD);
    if st.offered && st.cfg.share.on {
        let l = a.cut_left((a.w - GAP) / 2.0);
        a.cut_left(GAP);
        offer(ui, l, false);
        return offer(ui, a, true);
    }
    if st.offered {
        return offer(ui, a, false);
    }
    match st.room {
        Room::Home => home(ui, a),
        Room::Shelf => shelf(ui, a),
        Room::Phone => phone(ui, a),
        Room::Mirror => mirror(ui, a),
    }
}
fn head(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let y = r.y + 4.0;
    let mut x = r.x - 2.0;
    let files = kept(st).len();
    for (room, glyph, name) in [(Room::Home, g::HOUSE, tr("Home")), (Room::Shelf, g::STASH, tr("Shelf")), (Room::Phone, g::PHONE, tr("Phone")), (Room::Mirror, g::LENS, tr("Mirror"))] {
        if room == Room::Phone && !st.cfg.share.on {
            continue;
        }
        let on = match st.offered {
            true if st.to_phone => room == Room::Phone,
            true => room == Room::Shelf,
            false => st.room == room,
        };
        let count = if room == Room::Shelf && files > 0 { files.to_string() } else { String::new() };
        let more = if count.is_empty() { 0.0 } else { ui.p.measure(&count, 12.0, 600) + 5.0 };
        let b = rect(x, y, 34.0 + more, 25.0);
        if on {
            ui.p.fill(b, 12.5, c.track);
        }
        let col = if on { c.text } else { c.dim };
        if room == Room::Shelf {
            tray(ui, rect(b.x, b.y, 34.0, b.h).center(16.0, 13.0), col);
        } else {
            ui.p.icon(glyph, rect(b.x, b.y, 34.0, b.h), 14.5, col);
        }
        ui.text(&count, rect(b.x + 28.0, b.y, more + 4.0, b.h), 12.0, 600, col);
        ui.spot(b, name, 12.5, Act::Room(room)).role = Role::Radio(on);
        x += b.w + 4.0;
    }
    let gear = rect(r.right() - 32.0, y, 34.0, 25.0);
    ui.p.icon(g::GEAR, gear, 14.5, c.dim);
    ui.spot(gear, tr("Island settings…"), 12.5, Act::Open(What::Settings(Page::Island)));
    if loud(st) {
        let v = if st.sound.muted { 0.0 } else { st.sound.volume };
        let m = rect(r.cx() - 72.0, y, 144.0, 25.0);
        ui.p.icon(volume_glyph(st), rect(m.x, m.y, 18.0, m.h), 13.5, c.text);
        line(ui, rect(m.x + 26.0, m.cy() - 2.5, 82.0, 5.0), v, c.text);
        ui.right(&percent(v), rect(m.right() - 34.0, m.y, 34.0, m.h), 11.5, 600, c.dim);
    }
}

/// An open tray, 16 by 13.
fn tray(ui: &Ui, r: Rect, col: Color) {
    let k = r.h / 13.0;
    let at = |v: &[(f32, f32)]| v.iter().map(|(x, y)| (r.x + x * k, r.y + y * k)).collect::<Vec<_>>();
    let w = 1.5 * k;
    ui.p.pen(&at(&[(0.9, 7.2), (3.1, 1.6), (4.0, 0.9), (12.0, 0.9), (12.9, 1.6), (15.1, 7.2), (15.1, 11.0), (14.0, 12.1), (2.0, 12.1), (0.9, 11.0), (0.9, 7.2)]), w, col);
    ui.p.pen(&at(&[(0.9, 7.2), (4.8, 7.2), (5.7, 9.0), (10.3, 9.0), (11.2, 7.2), (15.1, 7.2)]), w, col);
}

/// What stands beside the main thing.
enum Tile {
    Of(Live),
    Day,
    Battery,
    Phone,
}
fn home(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    let c = ui.c;
    let v = st.going();
    let mut a = r;
    let main = a.cut_left(LEFT);
    a.cut_left(GAP);
    ui.p.fill(main, 20.0, c.well);
    match v.first() {
        Some(Live::Music) => music(ui, main),
        Some(Live::Timer) => timer(ui, main),
        Some(Live::Downloads) => loads(ui, main),
        Some(Live::Agents) => agents(ui, main),
        _ => calendar(ui, main),
    }
    // What goes on comes before what is always there.
    let dated = matches!(v.first(), None | Some(Live::Events));
    let day = (!dated && !v.contains(&Live::Events)).then_some(Tile::Day);
    let battery = st.battery.is_some().then_some(Tile::Battery);
    let phone = st.phone.battery.is_some().then_some(Tile::Phone);
    let tiles: Vec<Tile> = v.iter().skip(1).map(|l| Tile::Of(*l)).chain(day).chain(battery).chain(phone).take(2).collect();
    let chips = a.cut_bottom(CHIP);
    let n = tiles.len().max(1) as f32;
    let h = (a.h - GAP * n) / n;
    for t in tiles {
        let r = a.cut_top(h);
        a.cut_top(GAP);
        ui.p.fill(r, 16.0, c.well);
        match t {
            Tile::Of(l) => goes_on(ui, r, l),
            Tile::Day => day_tile(ui, r),
            Tile::Battery => battery_tile(ui, r),
            Tile::Phone => phone_tile(ui, r),
        }
    }
    let w = (chips.w - 12.0) / 3.0;
    let focus = st.cfg.home.focus_minutes;
    let all = [(g::TIMER, 5, tr("Timer"), Act::Timer(300)), (g::TIMER, 15, tr("Timer"), Act::Timer(900)), (g::FOCUS, focus, tr("Focus"), Act::Focus)];
    for (i, (glyph, min, name, act)) in all.into_iter().enumerate() {
        let r = rect(chips.x + i as f32 * (w + 6.0), chips.y, w, chips.h);
        let text = format!("{min} min");
        ui.p.fill(r, CHIP / 2.0, c.well);
        let tw = ui.p.measure(&text, 11.5, 600);
        let x = r.cx() - (tw + 17.0) / 2.0;
        ui.p.icon(glyph, rect(x, r.y, 12.0, r.h), 12.0, if i == 2 { AMBER } else { c.dim });
        ui.text(&text, rect(x + 17.0, r.y, tw + 2.0, r.h), 11.5, 600, c.text);
        ui.spot(r, &format!("{name} {text}"), CHIP / 2.0, act);
    }
}
/// A line in bold and one below it, in the middle of the height.
fn two(ui: &Ui, r: Rect, title: &str, sub: &str, col: Color) {
    let t = rect(r.x, r.cy() - 17.5, r.w, 18.0);
    ui.text(title, t, 13.0, 600, ui.c.text);
    ui.text(sub, rect(r.x, t.y + 17.5, r.w, 16.0), 11.5, 400, col);
}
/// A button at the right end of a tile, with a word or a symbol. Returns what is left.
fn at_the_end(ui: &mut Ui, r: Rect, label: Result<char, &str>, col: Color, back: Color, name: &str, act: Act) -> Rect {
    let mut r = r;
    let (w, h) = match label {
        Ok(_) => (30.0, 30.0),
        Err(s) => (ui.p.measure(s, 12.0, 600) + 24.0, 26.0),
    };
    let b = r.cut_right(w).center(w, h);
    ui.p.fill(b, h / 2.0, back);
    match label {
        Ok(gl) => ui.p.icon(gl, b, 13.0, col),
        Err(s) => ui.center(s, b, 12.0, 600, col),
    }
    ui.spot(b, name, h / 2.0, act);
    r.cut_right(8.0);
    r
}
/// Something else that goes on; a click puts it in the large place.
fn goes_on(ui: &mut Ui, r: Rect, l: Live) {
    use rancor_platform::media::Cmd;
    let (st, c) = (ui.st, ui.c);
    let s = ui.spot(r, name(l), 16.0, if l == Live::Events { Act::Open(What::Centre) } else { Act::Front(l) });
    s.alt = Act::Open(What::Menu(Menu::Live(Some(l))));
    let mut a = r.inset(11.0, 0.0);
    let pic = a.cut_left(30.0).center(30.0, 30.0);
    a.cut_left(10.0);
    match l {
        Live::Events => ui.p.icon(g::CALENDAR, pic, 20.0, RED),
        Live::Timer => sign(ui, l, pic),
        _ => sign(ui, l, pic.center(28.0, 28.0)),
    }
    match l {
        Live::Music => {
            let Some(t) = &st.track else { return };
            let (gl, n) = if t.playing { (g::PAUSE, tr("Pause")) } else { (g::PLAY, tr("Play")) };
            a = at_the_end(ui, a, Ok(gl), c.text, c.track, n, Act::Media(Cmd::Toggle));
            two(ui, a, &t.title, &t.artist, c.dim);
        }
        Live::Timer => {
            let Some(t) = &st.timer else { return };
            let (gl, n) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
            a = at_the_end(ui, a, Ok(gl), AMBER, AMBER.alpha(0.24), n, Act::TimerPause);
            two(ui, a, &countdown(t.left().as_secs_f32().ceil() as i64), if t.focus { tr("Focus") } else { tr("Timer") }, AMBER);
        }
        Live::Events => {
            let Some(e) = st.next_event().map(|i| &st.events[i]) else { return };
            if let Some(url) = meeting(&e.place) {
                a = at_the_end(ui, a, Err(tr("Join")), Color::BLACK, AMBER, &format!("{}, {}", tr("Join"), e.title), Act::Url(url));
            }
            two(ui, a, &format!("{} {}", st.clock(minutes(e.start)), e.title), &until(st, e.start), c.dim);
        }
        Live::Downloads => {
            let n = st.loads.len();
            let title = if n == 1 { st.loads[0].name().to_string() } else { format!("{} · {n}", tr("Downloads")) };
            let (all, fast) = (st.loads.iter().map(|l| l.size).sum(), st.loads.iter().map(|l| l.speed).sum::<f64>());
            two(ui, a, &title, &format!("{} · {}", bytes(all), speed(fast)), BLUE.mix(Color::WHITE, 0.3));
        }
        _ => {
            let v = st.busy_agents();
            let Some(x) = v.first() else { return };
            two(ui, a, &x.title, doing(x.phase), if x.phase.waits() { AMBER } else { c.dim });
        }
    }
}
/// Where a meeting is held, if that is a page on the web.
fn meeting(place: &str) -> Option<String> {
    place.split_whitespace().find(|w| w.starts_with("https://")).map(|w| w.trim_end_matches([',', ';', ')', '>']).to_string())
}
fn until(st: &State, start: i64) -> String {
    match (start - st.now + 59) / 60 {
        ..=0 => tr("now").into(),
        m @ 1..=59 => format!("{} {m} min", tr("in")),
        m if m % 60 == 0 || m > 300 => format!("{} {} h", tr("in"), (m + 30) / 60),
        m => format!("{} {} h {:02}", tr("in"), m / 60, m % 60),
    }
}
/// What comes next today, without what lasts all day.
fn next_today(st: &State) -> Option<(i64, i64, String, String)> {
    st.agenda(st.today()).into_iter().find(|e| e.0 > st.now).map(|e| (e.0, e.1, e.2, e.3))
}
fn day_tile(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.spot(r, tr("Calendar"), 16.0, Act::Open(What::Centre));
    let mut a = r.inset(11.0, 0.0);
    let d = st.today();
    let pic = a.cut_left(30.0).center(30.0, 32.0);
    a.cut_left(10.0);
    // A leaf of a calendar.
    ui.center(&rancor_core::i18n::weekday_short(d.weekday()).to_uppercase(), rect(pic.x - 4.0, pic.y - 1.0, pic.w + 8.0, 12.0), 9.0, 700, RED);
    ui.center(&d.d.to_string(), rect(pic.x - 4.0, pic.y + 9.0, pic.w + 8.0, 24.0), 20.0, 600, c.text);
    match next_today(st) {
        Some(e) => two(ui, a, &e.2, &format!("{} · {}", st.clock(minutes(e.0)), until(st, e.0)), c.dim),
        None => two(ui, a, tr("Nothing else today"), &capital(&long_date(d)), c.dim),
    }
}
fn battery_tile(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(b) = &st.battery else { return };
    ui.spot(r, tr("Battery and power"), 16.0, Act::Open(What::Quick(Quick::Power)));
    let tall = r.h > 80.0;
    let mut a = r.inset(11.0, 0.0);
    let pic = a.cut_left(30.0).center(26.0, 26.0);
    a.cut_left(10.0);
    let col = if b.plugged {
        GREEN
    } else if b.percent <= 20 {
        RED
    } else {
        c.text
    };
    if tall {
        // With nothing beside it there is room for all of it.
        let mut a = r.inset(16.0, 14.0);
        let mut top = a.cut_top(36.0);
        ui.p.icon(g::BOLT, top.cut_right(20.0), 17.0, if b.plugged { GREEN } else { c.faint });
        ui.text(&percent(b.percent as f32 / 100.0), top, 30.0, 600, c.text);
        a.cut_top(5.0);
        const PARTS: usize = 20;
        let row = a.cut_top(20.0);
        let step = (row.w + 3.0) / PARTS as f32;
        for i in 0..PARTS {
            let on = (b.percent as f32 / 100.0 * PARTS as f32 - i as f32).clamp(0.0, 1.0);
            ui.p.fill(rect(row.x + i as f32 * step, row.y, step - 3.0, row.h), 2.5, col.alpha(0.2 + 0.8 * on));
        }
        a.cut_top(5.0);
        return ui.text(&left(b), rect(a.x, a.y, a.w, 18.0), 12.0, 400, c.dim);
    }
    // Without a place of its own, the phone shares this one.
    if let Some(v) = st.phone.battery.filter(|_| st.going().iter().any(|l| *l != Live::Events)) {
        let half = r.w / 2.0;
        for (i, (glyph, v, col)) in [(g::LAPTOP, b.percent, col), (g::PHONE, v, if v <= 20 { RED } else { GREEN })].into_iter().enumerate() {
            let q = rect(r.x + 11.0 + i as f32 * half, r.y, half - 11.0, r.h);
            ui.p.ring(q.x + 15.0, q.cy(), 12.5, 3.4, v as f32 / 100.0, col, c.track);
            ui.p.icon(glyph, rect(q.x + 5.0, q.cy() - 10.0, 20.0, 20.0), 11.0, c.text);
            ui.text(&percent(v as f32 / 100.0), rect(q.x + 37.0, q.y, q.w - 37.0, q.h), 13.0, 600, c.text);
        }
        return;
    }
    ui.p.ring(pic.cx(), pic.cy(), 12.0, 3.4, b.percent as f32 / 100.0, col, c.track);
    ui.p.icon(g::BOLT, pic, 11.0, if b.plugged { GREEN } else { c.faint });
    two(ui, a, &percent(b.percent as f32 / 100.0), &left(b), c.dim);
}
fn phone_tile(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(v) = st.phone.battery else { return };
    ui.spot(r, &st.phone.called(), 16.0, Act::Open(if st.cfg.phone.messages { What::Messages } else { What::Settings(Page::Phone) }));
    let mut a = r.inset(11.0, 0.0);
    let pic = a.cut_left(30.0).center(26.0, 26.0);
    a.cut_left(10.0);
    let col = if v <= 20 { RED } else { GREEN };
    ui.p.ring(pic.cx(), pic.cy(), 12.0, 3.4, v as f32 / 100.0, col, c.track);
    ui.p.icon(g::PHONE, pic, 11.0, c.text);
    two(ui, a, &percent(v as f32 / 100.0), &st.phone.called(), c.dim);
}
/// How long the battery lasts, if Windows knows.
fn left(b: &rancor_platform::power::Battery) -> String {
    let say = if b.plugged { tr("Charging") } else { tr("On battery") };
    b.minutes.filter(|_| !b.plugged).map_or(say.to_string(), |m| format!("{} h {:02} min", m / 60, m % 60))
}

/// The days around today, and what is still to come.
fn calendar(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.spot(r, tr("Calendar"), 20.0, Act::Open(What::Centre));
    let mut a = r.inset(16.0, 14.0);
    let mut top = a.cut_top(42.0);
    let today = st.today();
    ui.text(&capital(rancor_core::i18n::month_short(today.m)), top.cut_left(62.0), 24.0, 700, c.text);
    let w = top.w / 7.0;
    for i in 0..7i64 {
        let d = today.add(i - 3);
        let x = rect(top.x + i as f32 * w, top.y, w, top.h);
        let far = (i - 3).unsigned_abs() as f32;
        let on = i == 3;
        let short = rancor_core::i18n::weekday_short(d.weekday()).to_uppercase();
        ui.center(&short, rect(x.x - 6.0, x.y + 1.0, x.w + 12.0, 13.0), 9.0, 600, if on { BLUE.mix(Color::WHITE, 0.25) } else { c.text.alpha(0.5 - far * 0.09) });
        ui.center(
            &format!("{:02}", d.d),
            rect(x.x - 6.0, x.y + 15.0, x.w + 12.0, 24.0),
            if on { 21.0 } else { 15.0 },
            600,
            if on { BLUE.mix(Color::WHITE, 0.12) } else { c.text.alpha(0.86 - far * 0.17) },
        );
    }
    a.cut_top(9.0);
    ui.p.fill(rect(a.x, a.y, a.w, 1.0), 0.0, c.line);
    a.cut_top(8.0);
    let all: Vec<_> = st.agenda(today).into_iter().filter(|e| e.1 > st.now).take(2).collect();
    if all.is_empty() {
        ui.p.icon(g::CALENDAR, rect(a.x, a.y + 5.0, a.w, 20.0), 17.0, c.faint);
        ui.center(tr("Nothing else today"), rect(a.x, a.y + 29.0, a.w, 18.0), 12.5, 400, c.dim);
        return;
    }
    let one = all.len() == 1;
    for (start, end, title, place, _) in all {
        let mut e = a.cut_top(if one { a.h } else { 30.0 });
        ui.p.fill(rect(e.x, e.y + 4.0, 3.5, if one { e.h - 8.0 } else { 22.0 }), 1.75, RED);
        e.cut_left(13.0);
        if let Some(url) = meeting(&place) {
            e = at_the_end(ui, e, Err(tr("Join")), Color::BLACK, AMBER, &format!("{}, {title}", tr("Join")), Act::Url(url));
        } else {
            let when = until(st, start);
            let w = ui.p.measure(&when, 12.5, 600) + 2.0;
            ui.right(&when, e.cut_right(w), 12.5, 600, RED);
            e.cut_right(8.0);
        }
        let mut time = st.clock(minutes(start));
        if end > start {
            time += &format!(" – {}", st.clock(minutes(end)));
        }
        if one {
            two(ui, e, &title, &time, c.dim);
        } else {
            let w = ui.p.measure(&title, 13.0, 600).min(e.w * 0.62) + 8.0;
            ui.text(&title, e.cut_left(w), 13.0, 600, c.text);
            ui.text(&time, e, 12.0, 400, c.dim);
        }
    }
}

fn music(ui: &mut Ui, r: Rect) {
    use rancor_platform::media::Cmd;
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let tint = music_color(st).mix(Color::WHITE, 0.12);
    let mut a = r.inset(14.0, 14.0);
    let cover = a.cut_left(120.0);
    match &st.cover {
        Some(k) => {
            ui.p.image(&k.1, cover, 18.0, 1.0);
            ui.p.stroke(cover, 18.0, 1.0, c.line);
            // Whose music it is.
            ui.picture(&IconRef::App(t.app.clone()), rect(cover.right() - 25.0, cover.bottom() - 25.0, 31.0, 31.0));
        }
        None => {
            ui.p.fill(cover, 18.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(56.0, 56.0));
        }
    }
    ui.spot(cover, &st.app_name(&t.app), 18.0, Act::App(t.app.clone()));
    a.cut_left(18.0);
    let mut top = a.cut_top(44.0);
    let wave = top.cut_right(24.0);
    if st.on_phone() {
        ui.p.icon(g::PHONE, rect(wave.x, wave.y, 24.0, 21.0), 16.0, tint);
    } else if t.playing {
        ui.out.wave = Some((rect(wave.x, wave.y + 3.0, 24.0, 15.0), tint));
    }
    top.cut_right(8.0);
    let title = rect(top.x, top.y, top.w, 21.0);
    if ui.p.measure(&t.title, 15.5, 600) > title.w && st.cfg.look.marquee && st.look.animations {
        ui.out.marquee = Some((title, t.title.clone(), Ui::style(15.5, 600, c.text, Align::Left)));
    } else {
        ui.text(&t.title, title, 15.5, 600, c.text);
    }
    let second = rect(a.x, top.y + 22.0, a.w, 19.0);
    if let Some(l) = st.line() {
        let full = ui.p.measure(l, 13.0, 600).max(1.0);
        ui.words("lyrics", second, l, Ui::style((13.0 * second.w / full).clamp(9.5, 13.0), 600, tint.mix(Color::WHITE, 0.35), Align::Left));
    } else {
        ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, second, 13.0, 400, c.dim);
    }
    a.cut_top(6.0);
    let mut low = a.cut_top(30.0);
    if t.duration > 0.0 {
        let now = t.now();
        let v = (now / t.duration) as f32;
        let bar = low.cut_top(12.0);
        let b = rect(bar.x, bar.cy() - 2.0, bar.w, 4.0);
        line(ui, b, v, tint);
        ui.p.circle((b.x + b.w * v).clamp(b.x + 5.0, b.right() - 5.0), b.cy(), 5.0, Color::WHITE);
        ui.text(&countdown(now as i64), rect(low.x, low.y, 60.0, 16.0), 11.0, 600, c.dim);
        ui.right(&format!("-{}", countdown((t.duration - now).max(0.0) as i64)), rect(low.right() - 60.0, low.y, 60.0, 16.0), 11.0, 600, c.dim);
        if t.can_seek {
            let s = ui.spot(bar, tr("Position"), 0.0, Act::Slide(Slide::Seek));
            s.role = Role::Slider;
            s.glow = None;
            s.value = v;
        }
    }
    let row = a;
    let at = |dx: f32, s: f32| rect(row.cx() + dx - s / 2.0, row.cy() - s / 2.0 + 1.0, s, s);
    let button = |ui: &mut Ui, r: Rect, glyph: char, size: f32, label: &str, on: bool, act: Act| {
        ui.p.icon(glyph, r, size, if on { c.text } else { c.faint });
        if on {
            ui.spot(r, label, r.h / 2.0, act);
        }
    };
    button(ui, at(-50.0, 34.0), g::PREV, 17.0, tr("Previous"), t.can_prev, Act::Media(Cmd::Prev));
    let (gl, l) = if t.playing { (g::PAUSE, tr("Pause")) } else { (g::PLAY, tr("Play")) };
    button(ui, at(0.0, 38.0), gl, 25.0, l, true, Act::Media(Cmd::Toggle));
    button(ui, at(50.0, 34.0), g::NEXT, 17.0, tr("Next"), t.can_next, Act::Media(Cmd::Next));
    if t.sources > 1 {
        button(ui, rect(row.right() - 28.0, row.cy() - 13.0, 28.0, 28.0), g::CAST, 14.0, tr("Another player"), true, Act::Media(Cmd::Other));
    }
}
/// How far it has come, as marks that go out one by one.
fn timer(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    let Some(t) = &ui.st.timer else { return };
    let mut a = r.inset(18.0, 14.0);
    let mut top = a.cut_top(38.0);
    let left = t.left().as_secs_f32();
    let digits = countdown(left.ceil() as i64);
    let w = ui.p.measure(&digits, 38.0, 400) + 4.0;
    ui.right(&digits, top.cut_right(w), 38.0, 400, if t.paused.is_some() { c.dim } else { AMBER });
    ui.text(if t.focus { tr("Focus") } else { tr("Timer") }, rect(top.x, top.y, top.w, 20.0), 15.0, 600, AMBER);
    ui.text(&format!("{} min", (t.total + 59) / 60), rect(top.x, top.y + 20.0, top.w, 16.0), 12.0, 400, c.dim);
    a.cut_top(9.0);
    const MARKS: usize = 45;
    let row = a.cut_top(26.0);
    let step = (row.w + 3.0) / MARKS as f32;
    let there = left / t.total.max(1) as f32 * MARKS as f32;
    for i in 0..MARKS {
        // Those in the middle are a little higher.
        let k = 1.0 - ((i as f32 - 22.0) / 22.0).abs();
        let h = 13.0 + 13.0 * k * k * (3.0 - 2.0 * k);
        let on = (there - i as f32).clamp(0.0, 1.0);
        let r = rect(row.x + i as f32 * step, row.cy() - h / 2.0, step - 3.0, h);
        ui.p.fill(r, 2.0, AMBER.alpha(0.22 + 0.78 * on));
    }
    a.cut_top(13.0);
    let w = (a.w - GAP) / 2.0;
    let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
    wide(ui, a.cut_left(w), gl, l, AMBER, AMBER.alpha(0.24), Act::TimerPause);
    a.cut_left(GAP);
    wide(ui, a, g::CLOSE, tr("End"), c.text, c.track, Act::TimerStop);
}
/// A button as wide as there is room.
fn wide(ui: &mut Ui, r: Rect, glyph: char, label: &str, col: Color, back: Color, act: Act) {
    ui.p.fill(r, r.h / 2.0, back);
    let w = ui.p.measure(label, 13.0, 600);
    let x = r.cx() - (w + 20.0) / 2.0;
    ui.p.icon(glyph, rect(x, r.y, 14.0, r.h), 12.5, col);
    ui.text(label, rect(x + 20.0, r.y, w + 2.0, r.h), 13.0, 600, col);
    ui.spot(r, label, r.h / 2.0, act);
}
/// A picture, a line in bold and one below it, one of `n` in the large place.
#[allow(clippy::too_many_arguments)]
fn entry(ui: &mut Ui, a: &mut Rect, n: usize, pic: impl FnOnce(&mut Ui, Rect), title: &str, sub: &str, col: Color, act: Act) {
    let r = a.cut_top(40.0);
    ui.spot(rect(r.x - 6.0, r.y, r.w + 12.0, r.h), title, 13.0, act);
    let s = if n == 1 { 32.0 } else { 28.0 };
    pic(ui, rect(r.x, r.cy() - s / 2.0, 32.0, s));
    two(ui, rect(r.x + 44.0, r.y, r.w - 44.0, r.h), title, sub, col);
}
/// Up to three lines, in the middle of the large place.
fn rows(r: Rect, n: usize) -> Rect {
    r.inset(16.0, 0.0).center(r.w - 32.0, 40.0 * n.clamp(1, 3) as f32)
}
fn loads(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let n = st.loads.len();
    let mut a = rows(r, n);
    for l in st.loads.iter().take(3) {
        let sub = if l.speed > 0.0 { format!("{} · {}", bytes(l.size), speed(l.speed)) } else { bytes(l.size) };
        let pic = |ui: &mut Ui, r: Rect| match l.name().contains('.') {
            true => ui.picture(&IconRef::File(l.path.clone()), r.center(r.h, r.h)),
            false => sign(ui, Live::Downloads, r.center(r.h, r.h)),
        };
        entry(ui, &mut a, n, pic, l.name(), &sub, c.dim, Act::Url(st.folder(rancor_core::config::DOWNLOADS)));
    }
}
fn agents(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let v = st.busy_agents();
    let n = v.len();
    let mut a = rows(r, n);
    for x in v.into_iter().take(3) {
        let waits = x.phase.waits();
        entry(ui, &mut a, n, |ui, r| sign(ui, Live::Agents, r.center(28.0, 28.0)), &x.title, doing(x.phase), if waits { AMBER } else { c.dim }, Act::Agent(x.id.clone()));
    }
}

/// Where files wait until they are needed.
fn shelf(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all = kept(st);
    ui.p.fill(r, 20.0, c.well);
    if all.is_empty() {
        tray(ui, rect(r.x, r.y + 36.0, r.w, 28.0).center(32.0, 26.0), c.dim);
        ui.center(tr("Drop files on the island"), rect(r.x, r.y + 71.0, r.w, 20.0), 13.5, 600, c.text);
        return ui.center(tr("They wait here until you need them"), rect(r.x, r.y + 91.0, r.w, 18.0), 12.0, 400, c.dim);
    }
    let shown = if all.len() > MOST { MOST - 1 } else { all.len() };
    let mut x = r.x + 1.0;
    for i in &all[..shown] {
        let t = rect(x, r.y, TILE, r.h);
        x += TILE;
        let StashKind::Files(f) = &i.kind else { continue };
        let pic = rect(t.cx() - 36.0, t.y + 20.0, 72.0, 72.0);
        ui.p.fill(pic, 17.0, c.track);
        if i.face().is_some() {
            super::clips::tile(ui, i, pic, 17.0);
        } else {
            ui.picture(&IconRef::File(f.first().cloned().unwrap_or_default()), pic.center(46.0, 46.0));
        }
        if f.len() > 1 {
            let b = rect(pic.right() - 14.0, pic.y - 6.0, 20.0, 20.0);
            ui.p.fill(b, 10.0, BLUE);
            ui.center(&f.len().to_string(), b, 11.0, 600, Color::WHITE);
        }
        let title = super::clips::title(i);
        ui.center(&title, rect(t.x + 5.0, pic.bottom() + 8.0, t.w - 10.0, 16.0), 11.5, 600, c.text);
        ui.center(&ago(st, i.at), rect(t.x + 5.0, pic.bottom() + 23.0, t.w - 10.0, 15.0), 10.5, 400, c.faint);
        let s = ui.spot(t.inset(3.0, 6.0), &format!("{title} · {}", ago(st, i.at)), 15.0, Act::Url(f.first().cloned().unwrap_or_default()));
        s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
        s.take = Some(i.id);
        s.tip = Some(title);
    }
    if all.len() > shown {
        let t = rect(x, r.y, TILE, r.h);
        let pic = rect(t.cx() - 36.0, t.y + 20.0, 72.0, 72.0);
        ui.p.fill(pic, 17.0, c.track);
        ui.center(&format!("+{}", all.len() - shown), pic, 20.0, 600, c.text);
        ui.center(tr("See all"), rect(t.x + 5.0, pic.bottom() + 8.0, t.w - 10.0, 16.0), 11.5, 600, c.text);
        ui.spot(t.inset(3.0, 6.0), tr("See all"), 15.0, Act::Open(What::Clips));
    }
}
/// Something is held over it.
fn offer(ui: &mut Ui, r: Rect, phone: bool) {
    let (st, c) = (ui.st, ui.c);
    if st.to_phone == phone {
        ui.p.fill(r, 20.0, BLUE.alpha(0.22));
        ui.p.stroke(r, 20.0, 1.5, BLUE);
    } else {
        ui.p.fill(r, 20.0, c.well);
    }
    let pic = rect(r.x, r.y + 21.0, r.w, 28.0);
    let (title, sub) = match (phone, st.cfg.share.on) {
        (true, _) => {
            ui.p.icon(g::PHONE, pic, 28.0, c.text);
            (tr("Send to the phone"), tr("Fetch it there, on the page"))
        }
        (_, two) => {
            tray(ui, pic.center(32.0, 26.0), c.text);
            (if two { tr("Shelf") } else { tr("Drop it here") }, if two { tr("It waits in the island") } else { tr("It waits in the island until you need it") })
        }
    };
    ui.center(title, rect(r.x, r.y + 55.0, r.w, 20.0), 14.0, 600, c.text);
    ui.center(sub, rect(r.x, r.y + 75.0, r.w, 17.0), 12.0, 400, c.dim);
}
/// The square code in a light field, whole pixels wide so that a camera sees clean edges.
pub(super) fn code(ui: &Ui, q: &rancor_core::qr::Code, r: Rect, radius: f32) {
    let k = ui.p.scale;
    let n = q.side as f32;
    let m = (r.w * k / (n + 7.0)).floor().max(1.0) / k;
    ui.p.fill(r, radius, Color::WHITE);
    let (x0, y0) = ui.p.whole(r.cx() - m * n / 2.0, r.cy() - m * n / 2.0);
    for y in 0..q.side {
        let mut x = 0;
        while x < q.side {
            let from = x;
            while x < q.side && q.at(x, y) {
                x += 1;
            }
            if x > from {
                ui.p.fill(rect(x0 + from as f32 * m, y0 + y as f32 * m, (x - from) as f32 * m, m), 0.0, Color::BLACK);
            }
            x += 1;
        }
    }
}
/// The way to the phone: the code for its camera, and what waits for it.
fn phone(ui: &mut Ui, r: Rect) {
    use crate::share::Hand;
    let (st, c) = (ui.st, ui.c);
    let s = &st.shared;
    ui.p.fill(r, 20.0, c.well);
    let mut a = r.inset(9.0, 9.0);
    let Some(q) = &s.code else {
        ui.p.icon(g::PHONE, rect(r.x, r.y + 34.0, r.w, 30.0), 28.0, c.dim);
        let say = if s.failed { tr("Windows did not let the page start") } else { tr("This computer is not in a network") };
        return ui.center(say, rect(r.x, r.y + 76.0, r.w, 20.0), 13.0, 600, c.text);
    };
    code(ui, q, a.cut_left(a.h), 13.0);
    a.cut_left(18.0);
    a.cut_right(5.0);
    let mut low = a.cut_bottom(CHIP);
    let chip = |ui: &mut Ui, low: &mut Rect, glyph, text: &str, act| {
        let w = ui.p.measure(text, 11.5, 600) + 42.0;
        let b = low.cut_left(w);
        low.cut_left(6.0);
        ui.p.fill(b, CHIP / 2.0, c.track);
        ui.p.icon(glyph, rect(b.x + 11.0, b.y, 14.0, b.h), 12.5, c.dim);
        ui.text(text, rect(b.x + 30.0, b.y, w - 38.0, b.h), 11.5, 600, c.text);
        ui.spot(b, text, CHIP / 2.0, act);
    };
    let sent = s.text.is_some();
    chip(ui, &mut low, if sent { g::CHECK } else { g::PASTE }, if sent { tr("The text waits on the page") } else { tr("Send the clipboard") }, Act::Share(Hand::Clipboard));
    if sent || !s.offers.is_empty() {
        chip(ui, &mut low, g::CLOSE, tr("Take it all back"), Act::Share(Hand::Back(None)));
    }
    if s.offers.is_empty() {
        let (title, sub) = if s.open() {
            (tr("The phone is on the page"), tr("Drop files on the island and they show up there"))
        } else {
            (tr("Point the camera of the phone at it"), tr("Files, photos and texts, both ways, in the same Wi-Fi"))
        };
        ui.text(title, rect(a.x, a.y + 24.0, a.w, 20.0), 14.0, 600, c.text);
        return ui.text(sub, rect(a.x, a.y + 45.0, a.w, 17.0), 12.0, 400, c.dim);
    }
    let more = s.offers.len().saturating_sub(3);
    let shown = if more > 0 { 2 } else { 3 };
    for o in s.offers.iter().take(shown) {
        let row = a.cut_top(31.0);
        let mut q = row;
        ui.picture(&IconRef::File(o.path.clone()), q.cut_left(22.0).center(20.0, 20.0));
        q.cut_left(10.0);
        let x = q.cut_right(26.0);
        ui.p.icon(g::CLOSE, x, 10.0, c.dim);
        ui.spot(x.center(24.0, 24.0), &format!("{}, {}", tr("Take it back"), o.name()), 12.0, Act::Share(Hand::Back(Some(o.id))));
        let there = s.got.contains(&o.id);
        let side = q.cut_right(84.0);
        ui.right(&if there { tr("Fetched").to_string() } else { bytes(o.size) }, side, 11.5, 500, if there { GREEN } else { c.dim });
        ui.text(o.name(), q, 12.5, 600, c.text);
    }
    if more > 0 {
        ui.text(&format!("+{}", s.offers.len() - shown), a.cut_top(31.0), 12.5, 600, c.dim);
    }
}
/// The camera, the other way round.
fn mirror(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    ui.p.fill(r, 20.0, c.well);
    let say = |ui: &mut Ui, glyph, title: &str| {
        ui.p.icon(glyph, rect(r.x, r.cy() - 36.0, r.w, 30.0), 28.0, c.dim);
        ui.center(title, rect(r.x, r.cy() + 4.0, r.w, 20.0), 13.0, 600, c.text);
    };
    match &ui.st.mirror {
        Mirror::On(_) => ui.out.mirror = Some((r, 20.0)),
        Mirror::Off => say(ui, g::CAMERA, ""),
        Mirror::None => say(ui, g::HIDE, tr("There is no camera")),
        Mirror::Denied => {
            say(ui, g::HIDE, tr("Windows keeps apps from using the camera"));
            let w = ui.p.measure(tr("Open the settings"), 12.0, 600) + 26.0;
            let b = rect(r.cx() - w / 2.0, r.cy() + 34.0, w, 28.0);
            ui.p.fill(b, 14.0, c.track);
            ui.center(tr("Open the settings"), b, 12.0, 600, c.text);
            ui.spot(b, tr("Open the settings"), 14.0, Act::Url("ms-settings:privacy-webcam".into()));
        }
    }
}
