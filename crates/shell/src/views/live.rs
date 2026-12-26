//! The island in the middle of the menu bar: small while something goes on, and opened.
use super::bar::{battery, doing, music_color, percent, speed, volume_glyph, Flow};
use super::home::ago;
use crate::state::*;
use crate::ui::*;
use rancor_compose::painter::Shared;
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
/// Its distance from the upper edge.
pub const TOP: f32 = 2.0;
/// How wide it is with nothing in it. Between two pictures there is as much room.
const IDLE: f32 = 88.0;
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
        Pill::Toast => 62.0,
        Pill::Volume | Pill::Phones | Pill::Flash | Pill::Shot | Pill::Code => NEWS,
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
        Pill::Idle => f.add(IDLE, |ui, r| using(ui, rect(r.right() - 20.0, r.y, 12.0, r.h))),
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
                f.gap(IDLE - k - 22.0);
            }
            f.add(22.0, |ui, r| {
                if t.playing {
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
            f.gap(34.0);
            f.sized(&countdown(t.left().as_secs_f32().ceil() as i64), &countdown(t.total), 12.5, 600, if t.paused.is_some() { c.dim } else { AMBER });
            f.gap(10.0);
        }
        Pill::Loads => {
            f.gap(4.0);
            f.add(k, |ui, r| sign(ui, Live::Downloads, r.center(k, k)));
            f.gap(26.0);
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
                f.gap(IDLE - k - 16.0);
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

// Opened.

const W: f32 = 372.0;
const PAD: f32 = 17.0;
const ROW: f32 = 38.0;
const LOUD: f32 = 30.0;
const SHELF: f32 = 62.0;
const TILE: f32 = 44.0;

/// Files that were dropped here and stay until they are taken away.
fn kept(st: &State) -> Vec<&StashItem> {
    st.stash.items.iter().filter(|i| i.pinned && matches!(i.kind, StashKind::Files(_))).take(7).collect()
}
fn loud(st: &State) -> bool {
    st.volume_until.is_some_and(|t| t > Instant::now())
}
fn main_height(st: &State, l: Option<Live>) -> f32 {
    match l {
        Some(Live::Music) => {
            let long = st.track.as_ref().is_some_and(|t| t.duration > 0.0);
            56.0 + 10.0 + if st.line().is_some() { 26.0 } else { 0.0 } + if long { 24.0 } else { 0.0 } + 38.0
        }
        Some(Live::Timer) => 52.0,
        Some(Live::Events) => 58.0,
        Some(Live::Downloads) => 46.0 * st.loads.len().clamp(1, 3) as f32,
        Some(Live::Agents) => 46.0 * st.busy_agents().len().clamp(1, 4) as f32,
        _ => 44.0,
    }
}
pub fn size(st: &State, _: &Shared, _: Ctx) -> (f32, f32) {
    let v = st.going();
    let others = v.len().saturating_sub(1) as f32 * ROW;
    let mut h = PAD * 2.0 + main_height(st, v.first().copied());
    if others > 0.0 {
        h += 10.0 + others;
    }
    if st.offered || !kept(st).is_empty() {
        h += 10.0 + SHELF;
    }
    if loud(st) {
        h += LOUD;
    }
    (W, h)
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let c = ui.c;
    let v = st.going();
    let mut a = ui.p.area().inset(PAD, PAD);
    // A click beside the buttons does nothing, the right button still offers what to do with it.
    let whole = ui.p.area();
    let s = ui.spot(whole, tr("Island"), 0.0, Act::None);
    s.glow = None;
    s.alt = Act::Open(What::Menu(Menu::Live(v.first().copied())));
    let r = a.cut_top(main_height(st, v.first().copied()));
    match v.first() {
        Some(Live::Music) => music(ui, r),
        Some(Live::Timer) => timer(ui, r),
        Some(Live::Events) => event(ui, r),
        Some(Live::Downloads) => loads(ui, r),
        Some(Live::Agents) => agents(ui, r),
        _ => rest(ui, r),
    }
    if v.len() > 1 {
        a.cut_top(5.0);
        ui.p.fill(rect(a.x, a.y, a.w, 1.0), 0.0, c.line);
        a.cut_top(5.0);
        for l in &v[1..] {
            other(ui, a.cut_top(ROW), *l);
        }
    }
    let all = kept(st);
    if st.offered || !all.is_empty() {
        a.cut_top(10.0);
        shelf(ui, a.cut_top(SHELF), &all);
    }
    if loud(st) {
        let v = if st.sound.muted { 0.0 } else { st.sound.volume };
        let mut r = a.cut_top(LOUD);
        r.cut_top(10.0);
        ui.p.icon(volume_glyph(st), r.cut_left(18.0), 14.0, c.text);
        r.cut_left(10.0);
        ui.right(&percent(v), r.cut_right(38.0), 12.0, 600, c.dim);
        r.cut_right(6.0);
        line(ui, rect(r.x, r.cy() - 3.0, r.w, 6.0), v, c.text);
    }
}

fn music(ui: &mut Ui, r: Rect) {
    use rancor_platform::media::Cmd;
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let mut a = r;
    let tint = music_color(st);
    let mut top = a.cut_top(56.0);
    let cover = top.cut_left(56.0);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 13.0, 1.0),
        None => {
            ui.p.fill(cover, 13.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(32.0, 32.0));
        }
    }
    ui.spot(cover, &st.app_name(&t.app), 13.0, Act::App(t.app.clone()));
    top.cut_left(13.0);
    let wave = top.cut_right(34.0);
    if t.playing {
        ui.out.wave = Some((wave.center(30.0, 20.0), tint));
    }
    top.cut_right(8.0);
    let (title, artist) = (rect(top.x, top.y + 8.0, top.w, 21.0), rect(top.x, top.y + 29.0, top.w, 19.0));
    if ui.p.measure(&t.title, 15.0, 600) > title.w && st.cfg.look.marquee && st.look.animations {
        ui.out.marquee = Some((title, t.title.clone(), Ui::style(15.0, 600, c.text, Align::Left)));
    } else {
        ui.text(&t.title, title, 15.0, 600, c.text);
    }
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, artist, 13.5, 400, c.dim);
    a.cut_top(10.0);
    if let Some(l) = st.line() {
        let r = a.cut_top(26.0);
        let full = ui.p.measure(l, 13.5, 600).max(1.0);
        ui.words("lyrics", rect(r.x, r.y + 2.0, r.w, 20.0), l, Ui::style((13.5 * r.w / full).clamp(10.0, 13.5), 600, tint.mix(Color::WHITE, 0.35), Align::Center));
    }
    if t.duration > 0.0 {
        let mut low = a.cut_top(24.0);
        let now = t.now();
        let w = ui.p.measure(&countdown(t.duration as i64), 11.5, 600) + 14.0;
        ui.text(&countdown(now as i64), low.cut_left(w), 11.5, 600, c.dim);
        ui.right(&format!("-{}", countdown((t.duration - now).max(0.0) as i64)), low.cut_right(w), 11.5, 600, c.dim);
        let v = (now / t.duration) as f32;
        line(ui, rect(low.x, low.cy() - 3.0, low.w, 6.0), v, Color::WHITE.alpha(0.88));
        if t.can_seek {
            let s = ui.spot(low, tr("Position"), 0.0, Act::Slide(Slide::Seek));
            s.role = Role::Slider;
            s.glow = None;
            s.value = v;
        }
    }
    let row = a.cut_top(38.0);
    let at = |dx: f32, s: f32| rect(row.cx() + dx - s / 2.0, row.cy() - s / 2.0 + 1.0, s, s);
    let button = |ui: &mut Ui, r: Rect, glyph: char, size: f32, label: &str, on: bool, act: Act| {
        ui.p.icon(glyph, r, size, if on { c.text } else { c.faint });
        if on {
            ui.spot(r, label, r.h / 2.0, act);
        }
    };
    button(ui, at(-66.0, 38.0), g::PREV, 20.0, tr("Previous"), t.can_prev, Act::Media(Cmd::Prev));
    let (gl, l) = if t.playing { (g::PAUSE, tr("Pause")) } else { (g::PLAY, tr("Play")) };
    button(ui, at(0.0, 40.0), gl, 27.0, l, true, Act::Media(Cmd::Toggle));
    button(ui, at(66.0, 38.0), g::NEXT, 20.0, tr("Next"), t.can_next, Act::Media(Cmd::Next));
    let side = row.w / 2.0 - 17.0;
    let out = if st.sound.devices.iter().any(|d| d.id == st.sound.device && d.headphones) { g::HEADPHONES } else { g::SPEAKER };
    ui.icon_button(at(side, 34.0), out, tr("Sound"), Act::Open(What::Quick(Quick::Sound)));
    if t.sources > 1 {
        ui.icon_button(at(-side, 34.0), g::CAST, tr("Another player"), Act::Media(Cmd::Other));
    }
}
fn round(ui: &mut Ui, r: Rect, glyph: char, col: Color, back: Color, label: &str, act: Act) {
    ui.p.circle(r.cx(), r.cy(), r.h / 2.0, back);
    ui.p.icon(glyph, r, r.h * 0.4, col);
    ui.spot(r, label, r.h / 2.0, act);
}
fn timer(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    let Some(t) = &ui.st.timer else { return };
    let mut a = r;
    let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
    round(ui, a.cut_left(48.0).center(48.0, 48.0), gl, AMBER, AMBER.alpha(0.26), l, Act::TimerPause);
    a.cut_left(10.0);
    round(ui, a.cut_left(48.0).center(48.0, 48.0), g::CLOSE, c.text, c.track, tr("End"), Act::TimerStop);
    let left = countdown(t.left().as_secs_f32().ceil() as i64);
    let w = ui.p.measure(&countdown(t.total).replace(|c: char| c.is_ascii_digit(), "8"), 36.0, 400).max(ui.p.measure(&left, 36.0, 400)) + 4.0;
    let digits = a.cut_right(w);
    ui.right(&left, digits, 36.0, 400, AMBER);
    a.cut_right(8.0);
    ui.right(if t.focus { tr("Focus") } else { tr("Timer") }, rect(a.x, a.y + 16.0, a.w, 24.0), 13.0, 600, AMBER);
}
fn event(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(e) = st.next_event().map(|i| &st.events[i]) else { return };
    ui.p.fill(rect(r.x, r.y + 3.0, 4.0, r.h - 6.0), 2.0, RED);
    let min = (e.start - st.now + 59) / 60;
    let when = if min > 0 { format!("{} {min} min", tr("in")) } else { tr("now").to_string() };
    let w = ui.p.measure(&when, 13.5, 600) + 4.0;
    ui.right(&when, rect(r.right() - w, r.y + 2.0, w, 21.0), 13.5, 600, RED);
    ui.text(&e.title, rect(r.x + 15.0, r.y + 2.0, r.w - w - 25.0, 21.0), 15.0, 600, c.text);
    ui.text(&format!("{} – {}", st.clock(minutes(e.start)), st.clock(minutes(e.end))), rect(r.x + 15.0, r.y + 23.0, r.w - 15.0, 17.0), 12.5, 400, c.dim);
    ui.text(&e.place, rect(r.x + 15.0, r.y + 40.0, r.w - 15.0, 17.0), 12.5, 400, c.faint);
}
/// A picture, a line in bold and one below it.
fn entry(ui: &mut Ui, r: Rect, pic: impl FnOnce(&mut Ui, Rect), title: &str, sub: &str, col: Color, act: Act) -> Rect {
    let c = ui.c;
    ui.spot(rect(r.x - 6.0, r.y, r.w + 12.0, r.h), title, 14.0, act);
    pic(ui, rect(r.x, r.cy() - 16.0, 32.0, 32.0));
    let t = rect(r.x + 43.0, r.cy() - 18.0, r.w - 43.0, 18.0);
    ui.text(title, t, 13.5, 600, c.text);
    ui.text(sub, t.offset(0.0, 18.0), 12.0, 400, col);
    r
}
fn loads(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = r;
    for l in st.loads.iter().take(3) {
        let sub = if l.speed > 0.0 { format!("{} · {}", bytes(l.size), speed(l.speed)) } else { bytes(l.size) };
        let pic = |ui: &mut Ui, r: Rect| match l.name().contains('.') {
            true => ui.picture(&IconRef::File(l.path.clone()), r),
            false => sign(ui, Live::Downloads, r),
        };
        entry(ui, a.cut_top(46.0), pic, l.name(), &sub, c.dim, Act::Url(st.folder(rancor_core::config::DOWNLOADS)));
    }
}
fn agents(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = r;
    for x in st.busy_agents().into_iter().take(4) {
        let waits = x.phase.waits();
        entry(ui, a.cut_top(46.0), |ui, r| sign(ui, Live::Agents, r.center(28.0, 28.0)), &x.title, doing(x.phase), if waits { AMBER } else { c.dim }, Act::Agent(x.id.clone()));
    }
}
/// Nothing goes on: what day it is, and what could be started.
fn rest(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = r;
    round(ui, a.cut_right(40.0).center(40.0, 40.0), g::FOCUS, AMBER, AMBER.alpha(0.24), &format!("{} {} min", tr("Focus"), st.cfg.home.focus_minutes), Act::Focus);
    for n in [15, 5] {
        a.cut_right(8.0);
        let b = a.cut_right(40.0).center(40.0, 40.0);
        ui.p.circle(b.cx(), b.cy(), 20.0, c.track);
        ui.center(&n.to_string(), b, 14.0, 600, c.text);
        ui.spot(b, &format!("{} {n} min", tr("Timer")), 20.0, Act::Timer(n * 60));
    }
    a.cut_right(10.0);
    let next = st.agenda(st.today()).into_iter().find(|e| e.0 > st.now);
    ui.text(&capital(&long_date(st.today())), rect(a.x, a.y + 3.0, a.w, 20.0), 14.5, 600, c.text);
    let sub = next.map_or_else(|| tr("Nothing else today").to_string(), |e| format!("{} {}", st.clock(minutes(e.0)), e.2));
    ui.text(&sub, rect(a.x, a.y + 23.0, a.w, 17.0), 12.5, 400, c.dim);
}
/// Something else that goes on; a click puts it first.
fn other(ui: &mut Ui, r: Rect, l: Live) {
    let (st, c) = (ui.st, ui.c);
    let (what, more) = match l {
        Live::Music => st.track.as_ref().map(|t| (t.title.clone(), t.artist.clone())).unwrap_or_default(),
        Live::Timer => st.timer.as_ref().map(|t| ((if t.focus { tr("Focus") } else { tr("Timer") }).to_string(), countdown(t.left().as_secs_f32().ceil() as i64))).unwrap_or_default(),
        Live::Events => st.next_event().map(|i| (st.events[i].title.clone(), st.clock(minutes(st.events[i].start)))).unwrap_or_default(),
        Live::Downloads => (st.loads.first().map_or(String::new(), |l| l.name().to_string()), bytes(st.loads.iter().map(|l| l.size).sum())),
        _ => st.busy_agents().first().map(|a| (a.title.clone(), doing(a.phase).to_string())).unwrap_or_default(),
    };
    let s = ui.spot(rect(r.x - 8.0, r.y + 1.0, r.w + 16.0, r.h - 2.0), &format!("{what}, {more}"), 12.0, Act::Front(l));
    s.alt = Act::Open(What::Menu(Menu::Live(Some(l))));
    let mut a = r;
    sign(ui, l, a.cut_left(22.0).center(22.0, 22.0));
    a.cut_left(11.0);
    let w = ui.p.measure(&more, 12.5, 400).min(a.w * 0.5) + 2.0;
    ui.right(&more, a.cut_right(w), 12.5, 400, c.dim);
    a.cut_right(10.0);
    ui.text(&what, a, 13.0, 600, c.text);
}
fn shelf(ui: &mut Ui, r: Rect, all: &[&StashItem]) {
    let st = ui.st;
    let c = ui.c;
    ui.p.fill(r, 17.0, if st.offered { BLUE.alpha(0.24) } else { c.well });
    if st.offered {
        ui.p.stroke(r, 17.0, 1.5, BLUE);
    }
    if all.is_empty() {
        let mut a = r.inset(16.0, 0.0);
        ui.p.icon(g::STASH, a.cut_left(24.0), 18.0, c.text);
        a.cut_left(10.0);
        ui.text(tr("Drop it here"), rect(a.x, a.cy() - 18.0, a.w, 18.0), 13.5, 600, c.text);
        ui.text(tr("It waits in the island until you need it"), rect(a.x, a.cy(), a.w, 17.0), 12.0, 400, c.dim);
        return;
    }
    let mut a = r.inset(8.0, 9.0);
    for i in all {
        let t = a.cut_left(TILE);
        a.cut_left(3.4);
        super::clips::tile(ui, i, t.center(40.0, 40.0), 9.0);
        let StashKind::Files(f) = &i.kind else { continue };
        if f.len() > 1 {
            let b = rect(t.right() - 18.0, t.y, 18.0, 18.0);
            ui.p.fill(b, 9.0, BLUE);
            ui.center(&f.len().to_string(), b, 10.5, 600, Color::WHITE);
        }
        let label = format!("{} · {}", super::clips::title(i), ago(st, i.at));
        let s = ui.spot(t, &label, 11.0, Act::Url(f.first().cloned().unwrap_or_default()));
        s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
        s.take = Some(i.id);
        s.tip = Some(super::clips::title(i));
    }
}
