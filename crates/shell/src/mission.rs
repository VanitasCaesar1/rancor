//! All windows next to each other, and the desktops above them. It has a window of its own on every
//! screen, below the bar: first it shows exactly what is there, then the live pictures lift off.
use crate::app::{App, Tick};
use crate::files::kit::style;
use crate::layout;
use crate::state::*;
use crate::ui::g;
use crate::win::{self, Button, Ev};
use rancor_compose::{Actor, Align, Painter, Stage};
use rancor_core::color::{Color, Palette};
use rancor_core::config::Edge;
use rancor_core::i18n::tr;
use rancor_core::{mission, rect, Rect};
use rancor_platform::desks::{Cmd, Desk};
use rancor_platform::{keys, wins};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The strip with the desktops: only their names, and with their pictures.
const LOW: f32 = 40.0;
const HIGH: f32 = 128.0;
const TILE: f32 = 76.0;
const TILE_GAP: f32 = 26.0;
/// How far the pointer moves before a window comes along.
const DRAG: f32 = 7.0;
/// Room below the windows for the name of one.
const NAME: f32 = 34.0;

pub struct Mission {
    /// Only the windows of this app.
    pub only: Option<String>,
    boards: Vec<Board>,
    /// The window pointed at, or chosen with the keyboard.
    at: Option<isize>,
    grab: Option<Held>,
    /// Who had the keyboard.
    before: isize,
    /// Everything is on its way back until then.
    ends: Option<Instant>,
    /// Who gets the keyboard at the end, if it is not clear yet.
    front: bool,
    large: bool,
}
struct Held {
    on: On,
    win: isize,
    from: (f32, f32),
    /// Where on the picture, as a part of it.
    grip: (f32, f32),
    moves: bool,
}
/// What is at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    Card(isize),
    Cross(isize),
    Desk(usize),
    /// The button that removes it.
    Drop(usize),
    Add,
    Strip,
    Nothing,
}

struct Card {
    win: isize,
    title: String,
    app: String,
    /// Where the window is on the screen, in pixels of it.
    home: Rect,
    /// Where its picture goes, in units; `None` for one that is not wanted here.
    place: Option<Rect>,
    pic: Actor,
}
struct Board {
    id: isize,
    /// Its place on the desktop.
    screen: Rect,
    scale: f32,
    w: f32,
    h: f32,
    /// Below the menu bar.
    top: f32,
    win: isize,
    stage: Stage,
    wall: Actor,
    dim: Actor,
    /// From the front to the back.
    cards: Vec<Card>,
    low: Actor,
    high: Actor,
    tiles: Vec<Actor>,
    wide: bool,
    /// What of the strip the pointer is on.
    lit: On,
    name: Actor,
    cross: Actor,
    named: Option<isize>,
}

fn px(r: Rect, k: f32) -> Rect {
    r.scale(k)
}
fn plate(c: &Palette) -> Color {
    if c.dark {
        Color::BLACK.alpha(0.62)
    } else {
        Color::WHITE.alpha(0.86)
    }
}
fn desk_name(d: &Desk, i: usize) -> String {
    if d.name.is_empty() {
        format!("{} {}", tr("Desktop"), i + 1)
    } else {
        d.name.clone()
    }
}

impl Board {
    fn new(a: &App, n: usize, only: Option<&str>) -> Result<Board> {
        let (o, st) = (&a.screens[n], &a.st);
        let (m, k) = (&o.m, o.scale);
        let win = win::board(m.x, m.y, m.w, m.h)?;
        let made = (|| {
            let stage = Stage::new(&a.gfx, win)?;
            let all = (m.w as f32, m.h as f32);
            let now = Instant::now();
            let mut wall = stage.actor(all)?;
            let desk = wins::desktop();
            // The desktop reaches over all screens.
            let from = wins::seen(desk).unwrap_or(rect(m.x as f32, m.y as f32, all.0, all.1));
            stage.picture(&mut wall, desk, (from.x - m.x as f32, from.y - m.y as f32), 1.0)?;
            wall.fade(now, 1.0, None)?;
            let mut dim = stage.actor(all)?;
            stage.tint(&mut dim, Color::BLACK)?;
            let mut cards = vec![];
            for w in st.wins.iter().filter(|w| !w.minimized && w.monitor == m.id).rev() {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                // So that it is there when its name is shown.
                st.icon(&id);
                // A window of a program that has just died has no picture.
                cards.extend(Card::new(&stage, w.hwnd, &w.title, id, (m.x, m.y), only, k).ok());
            }
            cards.reverse();
            let (low, high, cross, name) = (stage.actor((8.0, 8.0))?, stage.actor((8.0, 8.0))?, stage.actor((8.0, 8.0))?, stage.actor((8.0, 8.0))?);
            stage.commit();
            Ok(Board {
                id: m.id,
                screen: rect(m.x as f32, m.y as f32, all.0, all.1),
                scale: k,
                w: o.ctx.w,
                h: o.ctx.h,
                top: if st.mac() { layout::MENU_H } else { 0.0 },
                win,
                stage,
                wall,
                dim,
                cards,
                low,
                high,
                tiles: vec![],
                wide: false,
                lit: On::Nothing,
                name,
                cross,
                named: None,
            })
        })();
        made.inspect_err(|_| win::destroy(win))
    }
    fn strip(&self) -> f32 {
        self.top + if self.wide { HIGH } else { LOW }
    }
    /// The part of the screen where the windows go.
    fn room(&self, st: &State, ctx: crate::ui::Ctx, strip: f32) -> Rect {
        let mut r = rect(0.0, 0.0, self.w, self.h);
        r.cut_top(self.top + strip + 14.0);
        let (edge, deep) = if st.mac() { (st.cfg.bar.side, layout::dock(st, ctx).h + layout::DOCK_GAP) } else { (st.cfg.bar.edge, layout::STRIP) };
        match edge {
            Edge::Bottom => drop(r.cut_bottom(deep)),
            Edge::Top => drop(r.cut_top(deep)),
            Edge::Left => drop(r.cut_left(deep)),
            Edge::Right => drop(r.cut_right(deep)),
        }
        r.cut_bottom(NAME);
        r.inset(44.0, 6.0)
    }
    /// Send every window to its place.
    fn arrange(&mut self, st: &State, ctx: crate::ui::Ctx, motion: rancor_motion::Motion, now: Instant) -> Result<()> {
        // They keep their order when the desktops need more room, and only move closer.
        let (room, now_room) = (self.room(st, ctx, LOW), self.room(st, ctx, if self.wide { HIGH } else { LOW }));
        let less = now_room.h / room.h.max(1.0);
        let k = self.scale;
        let wanted: Vec<usize> = (0..self.cards.len()).filter(|i| self.cards[*i].place.is_some()).collect();
        let homes: Vec<Rect> = wanted.iter().map(|i| px(self.cards[*i].home, 1.0 / k)).collect();
        for (i, r) in wanted.into_iter().zip(mission::spread(&homes, room)) {
            let r = rect(now_room.cx() + (r.x - room.cx()) * less, now_room.y + (r.y - room.y) * less, r.w * less, r.h * less);
            let c = &mut self.cards[i];
            c.place = Some(r);
            c.pic.go(now, px(r, k), motion.spread())?;
            c.pic.corners(10.0 * k)?;
        }
        Ok(())
    }
    fn tile(&self, i: usize, n: usize) -> Rect {
        let w = TILE * self.w / self.h;
        let step = w + TILE_GAP;
        let step = step.min((self.w - 200.0) / n as f32);
        let left = (self.w - step * n as f32 + step - w) / 2.0;
        rect(left + i as f32 * step, self.top + 14.0, w, TILE)
    }
    fn plus(&self) -> Rect {
        rect(self.w - 74.0, self.top + 14.0 + (TILE - 48.0) / 2.0, 48.0, 48.0)
    }
    fn drop_of(&self, i: usize, n: usize) -> Rect {
        let t = self.tile(i, n);
        rect(t.x - 9.0, t.y - 9.0, 22.0, 22.0)
    }
    /// Paint the strip as it is now.
    fn letter(&mut self, a: &App, now: Instant) -> Result<()> {
        let (c, desks, k) = (&a.st.pal, &a.desks, self.scale);
        let n = desks.all.len();
        let (lit, top) = (self.lit, self.top);
        let ink = if c.dark { Color::WHITE } else { Color::BLACK };
        if self.wide {
            let tiles: Vec<Rect> = (0..n).map(|i| self.tile(i, n)).collect();
            let (plus, w) = (self.plus(), self.w);
            let drop_at = match lit {
                On::Desk(i) | On::Drop(i) if n > 1 && desks.moves => Some(self.drop_of(i, n)),
                _ => None,
            };
            let p0 = |p: &mut Painter| {
                p.fill(rect(0.0, 0.0, w, top + HIGH), 0.0, if c.dark { Color::BLACK.alpha(0.44) } else { Color::WHITE.alpha(0.58) });
                p.fill(rect(0.0, top + HIGH - 1.0, w, 1.0), 0.0, ink.alpha(0.12));
                for (i, t) in tiles.iter().enumerate() {
                    let here = i == desks.at;
                    let on = matches!(lit, On::Desk(j) | On::Drop(j) if i == j);
                    if here || on {
                        p.fill(t.inset(-3.5, -3.5), 11.5, if here { c.accent } else { ink.alpha(0.5) });
                    }
                    let r = rect(t.x - 12.0, t.bottom() + 6.0, t.w + 24.0, 20.0);
                    p.text(&desk_name(&desks.all[i], i), r, style(12.0, if here { 600 } else { 400 }, ink.alpha(if here || on { 0.95 } else { 0.7 }), Align::Center));
                }
                p.fill(plus, 14.0, ink.alpha(if lit == On::Add { 0.24 } else { 0.12 }));
                p.icon(g::ADD, plus, 17.0, ink.alpha(0.85));
            };
            self.stage.paint(&mut self.high, (self.w, top + HIGH), k, p0)?;
            if let Some(r) = drop_at {
                self.stage.paint(&mut self.cross, (24.0, 24.0), k, |p| cross(p, c, matches!(lit, On::Drop(_))))?;
                self.stage.order(&self.cross, None)?;
                self.cross.go(now, px(r, k), None)?;
                self.cross.fade(now, 1.0, None)?;
            } else if self.named.is_none() {
                self.cross.fade(now, 0.0, None)?;
            }
        } else {
            let sh = &a.gfx.shared;
            let names: Vec<String> = desks.all.iter().enumerate().map(|(i, d)| desk_name(d, i)).collect();
            let wide: Vec<f32> = names.iter().map(|t| sh.measure(t, 13.0, 600, None).0.ceil() + 28.0).collect();
            let all = wide.iter().sum::<f32>() + 8.0 * (n.max(1) - 1) as f32;
            let w = self.w;
            self.stage.paint(&mut self.low, (w, top + LOW), k, |p| {
                let mut x = (w - all) / 2.0;
                for (i, t) in names.iter().enumerate() {
                    let r = rect(x, top + 9.0, wide[i], 26.0);
                    if i == desks.at {
                        p.fill(r, 13.0, plate(c));
                    }
                    p.text(t, r, style(13.0, if i == desks.at { 600 } else { 500 }, if i == desks.at { ink.alpha(0.95) } else { Color::WHITE.alpha(0.85) }, Align::Center));
                    x += wide[i] + 8.0;
                }
            })?;
        }
        Ok(())
    }
    /// Little live desktops.
    fn furnish(&mut self, a: &App, now: Instant) -> Result<()> {
        self.tiles.clear();
        let n = a.desks.all.len();
        for (i, d) in a.desks.all.iter().enumerate() {
            let mut t = self.stage.actor((self.screen.w, self.screen.h))?;
            let desk = wins::desktop();
            let from = wins::seen(desk).unwrap_or(self.screen);
            self.stage.picture(&mut t, desk, (from.x - self.screen.x, from.y - self.screen.y), 1.0)?;
            let own: Vec<isize> = if i == a.desks.at {
                a.st.wins.iter().filter(|w| !w.minimized && w.monitor == self.id).map(|w| w.hwnd).collect()
            } else {
                a.desks.away.iter().filter(|w| w.1 == d.id).map(|w| w.0).collect()
            };
            // Pictures so small need not be of everything there is.
            for h in own.into_iter().take(12).rev() {
                if let Some(r) = wins::seen(h).filter(|r| r.meets(&self.screen)) {
                    let _ = self.stage.picture(&mut t, h, (r.x - self.screen.x, r.y - self.screen.y), 1.0);
                }
            }
            let r = self.tile(i, n);
            t.go(now, px(r, self.scale), None)?;
            t.corners(8.0 * self.scale)?;
            self.tiles.push(t);
        }
        Ok(())
    }
    /// Show the pictures of the desktops, or only their names.
    fn widen(&mut self, a: &App, on: bool, now: Instant) -> Result<()> {
        self.wide = on;
        self.lit = On::Nothing;
        let (s, k) = (a.motion.spread(), self.scale);
        if on {
            self.furnish(a, now)?;
        }
        self.letter(a, now)?;
        let up = -HIGH * k;
        let all = rect(0.0, 0.0, self.w * k, 1.0);
        if on {
            self.high.go(now, all.offset(0.0, up), None)?;
            self.stage.order(&self.high, None)?;
        }
        self.high.go(now, if on { all } else { all.offset(0.0, up) }, s)?;
        self.high.fade(now, on as u8 as f32, s)?;
        self.low.go(now, all, None)?;
        self.low.fade(now, !on as u8 as f32, s)?;
        for t in &mut self.tiles {
            let to = t.at();
            if on {
                self.stage.order(t, None)?;
                t.go(now, to.offset(0.0, up), None)?;
                t.go(now, to, s)?;
            } else {
                t.go(now, to.offset(0.0, up), s)?;
            }
            t.fade(now, on as u8 as f32, s)?;
        }
        self.stage.order(&self.cross, None)
    }
    fn hit(&self, a: &App, x: f32, y: f32) -> On {
        let n = a.desks.all.len();
        if y < self.strip() {
            if self.wide {
                if self.plus().contains(x, y) {
                    return On::Add;
                }
                // The button on the corner of one is there while the pointer is on that one.
                if let On::Desk(i) | On::Drop(i) = self.lit {
                    if i < n && n > 1 && a.desks.moves && self.drop_of(i, n).contains(x, y) {
                        return On::Drop(i);
                    }
                }
                if let Some(i) = (0..n).find(|i| self.tile(*i, n).inset(-8.0, -8.0).contains(x, y)) {
                    return On::Desk(i);
                }
            }
            return On::Strip;
        }
        if let Some(c) = self.named.and_then(|h| self.card(h)) {
            if c.cross().contains(x, y) {
                return On::Cross(c.win);
            }
        }
        self.cards.iter().find(|c| c.place.is_some_and(|r| r.contains(x, y))).map_or(On::Nothing, |c| On::Card(c.win))
    }
    fn card(&self, h: isize) -> Option<&Card> {
        self.cards.iter().find(|c| c.win == h)
    }
    /// Mark one of them: a line around it, its name below and the button to close it.
    fn mark(&mut self, a: &App, at: Option<isize>, now: Instant) -> Result<()> {
        let at = at.filter(|h| self.card(*h).is_some_and(|c| c.place.is_some()));
        if at == self.named {
            return Ok(());
        }
        let (k, c) = (self.scale, &a.st.pal);
        for card in &mut self.cards {
            if at == Some(card.win) {
                self.stage.outline(&mut card.pic, c.accent, 4.0 * k)?;
            } else {
                card.pic.plain()?;
            }
        }
        self.named = at;
        let quick = a.motion.follow();
        let Some((r, title, app)) = at.and_then(|h| self.card(h)).and_then(|c| Some((c.place?, c.title.clone(), c.app.clone()))) else {
            self.name.fade(now, 0.0, quick)?;
            return self.cross.fade(now, 0.0, quick);
        };
        let w = (a.gfx.shared.measure(&title, 13.0, 500, None).0.ceil() + 44.0).clamp(80.0, (r.w + 60.0).clamp(180.0, 520.0));
        let icon = a.st.icon(&app);
        self.stage.paint(&mut self.name, (w, 28.0), k, |p| {
            p.fill(p.area(), 14.0, plate(c));
            let i = rect(9.0, 5.0, 18.0, 18.0);
            match &icon {
                Some(b) => p.image_fit(b, i, 1.0),
                None => p.icon(g::WINDOW, i, 14.0, c.text),
            }
            p.text(&title, rect(33.0, 0.0, w - 44.0, 28.0), style(13.0, 500, c.text, Align::Left));
        })?;
        let x = (r.cx() - w / 2.0).clamp(8.0, (self.w - w - 8.0).max(8.0));
        self.name.go(now, px(rect(x, r.bottom() + 8.0, w, 28.0), k), None)?;
        self.name.fade(now, 1.0, quick)?;
        self.stage.paint(&mut self.cross, (24.0, 24.0), k, |p| cross(p, c, false))?;
        self.cross.go(now, px(rect(r.x - 10.0, r.y - 10.0, 24.0, 24.0), k), None)?;
        self.cross.fade(now, 1.0, quick)?;
        self.stage.order(&self.name, None)?;
        self.stage.order(&self.cross, None)
    }
}
/// The button that closes something.
fn cross(p: &mut Painter, c: &Palette, on: bool) {
    let r = p.area().inset(1.0, 1.0);
    p.fill(r, r.h / 2.0, if on { c.accent } else { plate(c).alpha(0.92) });
    p.stroke(r, r.h / 2.0, 1.0, c.text.alpha(0.18));
    p.icon(g::CLOSE, r, 9.5, if on { Color::WHITE } else { c.text });
}

impl Card {
    fn new(stage: &Stage, h: isize, title: &str, app: String, (x, y): (i32, i32), only: Option<&str>, k: f32) -> Result<Card> {
        let home = wins::seen(h).ok_or(windows::Win32::Foundation::E_INVALIDARG)?.offset(-x as f32, -y as f32);
        let mut pic = stage.actor((home.w, home.h))?;
        let size = stage.picture(&mut pic, h, (0.0, 0.0), 1.0)?;
        pic.resize(size, 0.0)?;
        stage.shade(&pic, 30.0 * k, 0.5)?;
        let now = Instant::now();
        pic.go(now, home, None)?;
        pic.corners(8.0 * k)?;
        pic.fade(now, 1.0, None)?;
        let place = only.is_none_or(|o| o == app).then_some(home);
        Ok(Card { win: h, title: title.into(), app, home, place, pic })
    }
    fn cross(&self) -> Rect {
        self.place.map_or(Rect::default(), |r| rect(r.x - 10.0, r.y - 10.0, 24.0, 24.0))
    }
}

impl App {
    /// Is it open, and not on its way back?
    pub fn overview(&self) -> bool {
        self.mission.as_ref().is_some_and(|m| m.ends.is_none())
    }
    pub fn toggle_mission(&mut self, only: Option<String>) {
        if self.overview() {
            return self.end_mission(None);
        }
        if self.game || self.run.hands_off && self.screens.is_empty() {
            return;
        }
        self.close(false);
        self.hide_tip();
        // One that is still on its way back makes room for the new one.
        self.drop_mission();
        self.windows();
        if only.as_ref().is_some_and(|id| !self.st.wins.iter().any(|w| !w.minimized && self.st.owner.get(&w.hwnd) == Some(id))) {
            return;
        }
        let _ = self.desks_to().send(Cmd::Look);
        let boards: Result<Vec<Board>> = (0..self.screens.len()).map(|n| Board::new(self, n, only.as_deref())).collect();
        let mut boards = match boards {
            Ok(b) if !b.is_empty() => b,
            _ => {
                // Windows does not hand out the pictures: its own view of them has to do.
                keys::send(&[VK_LWIN], VK_TAB);
                return;
            }
        };
        let here = self.here();
        for (b, s) in boards.iter().zip(&self.screens) {
            win::under(b.win, s.show);
        }
        // Let them be seen once before anything moves, or the first part of the way is lost.
        win::next_frame();
        let now = Instant::now();
        for b in &mut boards {
            let ctx = self.screens.iter().find(|s| s.m.id == b.id).map(|s| s.ctx).unwrap();
            let _ = b.arrange(&self.st, ctx, self.motion, now);
            let _ = b.dim.fade(now, if self.st.pal.dark { 0.3 } else { 0.16 }, self.motion.spread());
            for c in b.cards.iter_mut().filter(|c| c.place.is_none()) {
                let _ = c.pic.fade(now, 0.0, self.motion.retreat());
            }
            let _ = b.letter(self, now);
            let _ = b.low.go(now, rect(0.0, 0.0, b.w * b.scale, 1.0), None);
            let _ = b.low.fade(now, 1.0, self.motion.spread());
            b.stage.commit();
        }
        let before = wins::foreground();
        let first = boards.iter().find(|b| b.id == here).or(boards.first()).map(|b| b.win).unwrap_or(0);
        self.mission = Some(Mission { only, boards, at: None, grab: None, before, ends: None, front: false, large: false });
        if !self.run.hands_off {
            win::focus(first);
            for s in &self.screens {
                s.raise();
            }
        }
        self.dirty |= crate::views::topic::VIEW;
    }
    fn desks_to(&mut self) -> &std::sync::mpsc::Sender<Cmd> {
        self.to.desks.get_or_insert_with(|| rancor_platform::desks::start(self.link.post(crate::jobs::Msg::Desks)))
    }
    /// Go back to where the windows are, in front the one that was chosen.
    pub fn end_mission(&mut self, to: Option<isize>) {
        let (now, motion) = (Instant::now(), self.motion);
        let Some(m) = self.mission.as_mut().filter(|m| m.ends.is_none()) else { return };
        let to = to.filter(|h| wins::exists(*h));
        let spring = motion.retreat();
        for b in &mut m.boards {
            for c in &mut b.cards {
                let _ = c.pic.plain();
                if let Some(h) = wins::seen(c.win) {
                    c.home = h.offset(-b.screen.x, -b.screen.y);
                }
            }
            if let Some(c) = to.and_then(|h| b.cards.iter().find(|c| c.win == h)) {
                let _ = b.stage.order(&c.pic, None);
            }
            for c in &mut b.cards {
                let _ = c.pic.go(now, c.home, spring);
                let _ = c.pic.corners(8.0 * b.scale);
                let _ = c.pic.fade(now, 1.0, spring);
            }
            for a in [&mut b.dim, &mut b.low, &mut b.high, &mut b.name, &mut b.cross].into_iter().chain(&mut b.tiles) {
                let _ = a.fade(now, 0.0, spring);
            }
            b.stage.commit();
        }
        let time = spring.map_or(0.0, |s| s.settle(0.002));
        m.ends = Some(now + Duration::from_secs_f32(time));
        m.grab = None;
        // The real one comes to the front below the pictures.
        let next = to.unwrap_or(m.before);
        if !self.run.hands_off && wins::exists(next) {
            wins::front(next);
        }
        self.later(Tick::Mission, (time * 1000.0) as u64);
        self.dirty |= crate::views::topic::VIEW;
    }
    /// To another desktop: its little picture becomes the screen.
    fn enter_desk(&mut self, i: usize) {
        if i == self.desks.at {
            return self.end_mission(None);
        }
        let Some(id) = self.desks.all.get(i).map(|d| d.id) else { return };
        let _ = self.desks_to().send(Cmd::Go(id));
        let (now, spring) = (Instant::now(), self.motion.spread());
        let Some(m) = self.mission.as_mut() else { return };
        for b in &mut m.boards {
            if b.tiles.get(i).is_none_or(|t| !t.seen()) {
                // Only the names were on show here.
                let _ = b.wall.fade(now, 0.0, spring);
                let _ = b.dim.fade(now, 0.0, spring);
                b.cards.iter_mut().for_each(|c| drop(c.pic.fade(now, 0.0, spring)));
                let _ = b.low.fade(now, 0.0, spring);
            } else if let Some(t) = b.tiles.get_mut(i) {
                let _ = b.stage.order(t, None);
                let _ = t.go(now, rect(0.0, 0.0, b.screen.w, b.screen.h), spring);
                let _ = t.corners(0.0);
            }
            for a in [&mut b.name, &mut b.cross] {
                let _ = a.fade(now, 0.0, None);
            }
            b.stage.commit();
        }
        let time = spring.map_or(0.0, |s| s.settle(0.002)).max(0.12);
        (m.ends, m.front) = (Some(now + Duration::from_secs_f32(time)), true);
        self.later(Tick::Mission, (time * 1000.0) as u64);
    }
    /// It has come to its end.
    pub fn drop_mission(&mut self) {
        self.cancel(Tick::Mission);
        let Some(m) = self.mission.take() else { return };
        for b in &m.boards {
            win::visible(b.win, false);
        }
        let front = m.front;
        for b in m.boards {
            let w = b.win;
            drop(b);
            win::destroy(w);
        }
        if front && !self.run.hands_off {
            self.windows();
            if let Some(w) = self.st.wins.iter().find(|w| !w.minimized) {
                wins::front(w.hwnd);
            }
        }
        self.after(Tick::Trim, 3000);
    }

    /// The windows have changed while they are on show.
    pub fn mission_windows(&mut self) {
        let (now, motion) = (Instant::now(), self.motion);
        let Some(mut m) = self.mission.take_if(|m| m.ends.is_none()) else { return };
        for b in &mut m.boards {
            let there: Vec<isize> = self.st.wins.iter().filter(|w| !w.minimized && w.monitor == b.id).map(|w| w.hwnd).collect();
            let had = b.cards.len();
            b.cards.retain(|c| there.contains(&c.win));
            let mut new = b.cards.len() != had;
            for h in there {
                if b.card(h).is_none() {
                    let Some(w) = self.st.wins.iter().find(|w| w.hwnd == h) else { continue };
                    let id = self.st.owner.get(&h).cloned().unwrap_or_default();
                    if let Ok(mut c) = Card::new(&b.stage, h, &w.title, id, (b.screen.x as i32, b.screen.y as i32), m.only.as_deref(), b.scale) {
                        let _ = c.pic.fade(now, 0.0, None);
                        let _ = c.pic.fade(now, c.place.is_some() as u8 as f32, motion.spread());
                        b.cards.insert(0, c);
                        new = true;
                    }
                }
            }
            if new {
                let _ = b.mark(self, None, now);
                if let Some(ctx) = self.screens.iter().find(|s| s.m.id == b.id).map(|s| s.ctx) {
                    let _ = b.arrange(&self.st, ctx, motion, now);
                }
                if b.wide {
                    let _ = b.furnish(self, now);
                    b.tiles.iter_mut().for_each(|t| drop(t.fade(now, 1.0, None)));
                }
                b.stage.commit();
            }
        }
        m.at = m.at.filter(|h| m.boards.iter().any(|b| b.card(*h).is_some()));
        self.mission = Some(m);
    }
    /// The desktops are different ones now.
    pub fn mission_desks(&mut self) {
        let now = Instant::now();
        let Some(mut m) = self.mission.take_if(|m| m.ends.is_none()) else { return };
        for b in &mut m.boards {
            b.lit = On::Nothing;
            if b.wide {
                let _ = b.furnish(self, now);
                b.tiles.iter_mut().for_each(|t| drop(t.fade(now, 1.0, None)));
            }
            let _ = b.letter(self, now);
            b.stage.commit();
        }
        self.mission = Some(m);
    }

    /// Something happened on one of its windows, or a key was pressed while it is open. Answers whether it was for us.
    pub fn mission_event(&mut self, e: &Ev) -> bool {
        let Some(m) = &self.mission else { return false };
        let ours = |h: isize| m.boards.iter().position(|b| b.win == h);
        match *e {
            Ev::Move(h, x, y) => ours(h).map(|n| self.mission_moved(n, x, y)).is_some(),
            Ev::Press(h, b, x, y) => ours(h).map(|n| self.mission_press(n, b, x, y)).is_some(),
            Ev::Release(h, b, x, y) => ours(h).map(|n| self.mission_release(n, b, x, y)).is_some(),
            Ev::Leave(h) => ours(h).is_some(),
            Ev::Wheel(h, ..) => ours(h).is_some(),
            Ev::Active(h, on) => match ours(h) {
                Some(_) => {
                    // Somebody else wants to be seen.
                    if !on && self.overview() && !self.mission.as_ref().is_some_and(|m| m.boards.iter().any(|b| b.win == wins::foreground())) {
                        if let Some(m) = &mut self.mission {
                            m.before = 0;
                        }
                        self.end_mission(None);
                    }
                    true
                }
                None => false,
            },
            Ev::Key(k) if self.overview() => {
                self.mission_key(VIRTUAL_KEY(k));
                true
            }
            Ev::Char(_) => self.overview(),
            Ev::Display => {
                self.drop_mission();
                false
            }
            _ => false,
        }
    }
    fn with_board(&mut self, n: usize, f: impl FnOnce(&mut App, &mut Mission, &mut Board)) {
        let Some(mut m) = self.mission.take() else { return };
        if n < m.boards.len() {
            let mut b = m.boards.remove(n);
            f(self, &mut m, &mut b);
            b.stage.commit();
            m.boards.insert(n, b);
        }
        self.mission = Some(m);
    }
    fn mission_moved(&mut self, n: usize, x: i32, y: i32) {
        if !self.overview() {
            return;
        }
        self.with_board(n, |a, m, b| {
            let (x, y) = (x as f32 / b.scale, y as f32 / b.scale);
            let now = Instant::now();
            let ctx = a.screens.iter().find(|s| s.m.id == b.id).map(|s| s.ctx);
            let mut wide = b.wide;
            if let Some(h) = &mut m.grab {
                if !h.moves && matches!(h.on, On::Card(_)) && (x - h.from.0).hypot(y - h.from.1) > DRAG {
                    h.moves = true;
                    let _ = b.mark(a, None, now);
                    if let Some(c) = b.card(h.win) {
                        let _ = b.stage.order(&c.pic, None);
                    }
                }
                if !h.moves {
                    return;
                }
                wide = a.desks.moves;
                if wide && !b.wide {
                    let _ = b.widen(a, true, now);
                }
                let (grip, end) = (h.grip, b.strip());
                let k = b.scale;
                if let Some(c) = b.cards.iter_mut().find(|c| c.win == h.win) {
                    let r = c.place.unwrap_or(c.home);
                    // The nearer to the desktops, the smaller.
                    let t = ((y - end) / 300.0).clamp(0.0, 1.0);
                    let small = (110.0 / r.w).min(1.0);
                    let s = small + (0.92 - small).max(0.0) * t * (2.0 - t);
                    let (w, high) = (r.w * s, r.h * s);
                    let _ = c.pic.go(now, px(rect(x - w * grip.0, y - high * grip.1, w, high), k), None);
                    let _ = b.stage.order(&c.pic, None);
                }
                let lit = match b.hit(a, x, y) {
                    On::Desk(i) | On::Drop(i) => On::Desk(i),
                    On::Add => On::Add,
                    _ => On::Nothing,
                };
                if lit != b.lit {
                    b.lit = lit;
                    let _ = b.letter(a, now);
                    let _ = b.cross.fade(now, 0.0, None);
                }
                return;
            }
            if !b.wide && y < b.strip() {
                wide = true;
            } else if b.wide && y > b.strip() + 30.0 {
                wide = false;
            }
            if wide != b.wide {
                let _ = b.mark(a, None, now);
                let _ = b.widen(a, wide, now);
                if let Some(ctx) = ctx {
                    let _ = b.arrange(&a.st, ctx, a.motion, now);
                }
            }
            let on = b.hit(a, x, y);
            let lit = if matches!(on, On::Desk(_) | On::Drop(_) | On::Add) { on } else { On::Nothing };
            if lit != b.lit {
                b.lit = lit;
                let _ = b.letter(a, now);
            }
            let at = match on {
                On::Card(h) | On::Cross(h) => Some(h),
                _ => None,
            };
            if !m.large && at != b.named {
                m.at = at;
                let _ = b.mark(a, at, now);
            }
        });
    }
    fn mission_press(&mut self, n: usize, button: Button, x: i32, y: i32) {
        if !self.overview() {
            return;
        }
        self.with_board(n, |a, m, b| {
            let (x, y) = (x as f32 / b.scale, y as f32 / b.scale);
            let on = b.hit(a, x, y);
            let win = match on {
                On::Card(h) => h,
                _ => 0,
            };
            let r = b.card(win).and_then(|c| c.place).unwrap_or(rect(0.0, 0.0, 1.0, 1.0));
            if button == Button::Left {
                win::capture(Some(b.win));
            }
            m.grab = Some(Held { on, win, from: (x, y), grip: ((x - r.x) / r.w, (y - r.y) / r.h), moves: false });
        });
    }
    fn mission_release(&mut self, n: usize, button: Button, x: i32, y: i32) {
        win::capture(None);
        if !self.overview() {
            return;
        }
        enum Do {
            None,
            Close,
            Go(isize),
            Desk(usize),
            Send(Cmd),
        }
        let mut then = Do::None;
        self.with_board(n, |a, m, b| {
            let (x, y) = (x as f32 / b.scale, y as f32 / b.scale);
            let Some(h) = m.grab.take() else { return };
            let on = b.hit(a, x, y);
            let now = Instant::now();
            if h.moves {
                let there = match on {
                    On::Desk(i) if i != a.desks.at => a.desks.all.get(i).map(|d| Cmd::Move(h.win, d.id)),
                    On::Add => Some(Cmd::MoveToNew(h.win)),
                    _ => None,
                };
                if let Some(c) = there {
                    then = Do::Send(c);
                    // It is on its way; if Windows does not let it go, it comes back with the next look.
                    if let Some(c) = b.cards.iter_mut().find(|c| c.win == h.win) {
                        let _ = c.pic.fade(now, 0.0, a.motion.follow());
                    }
                } else if let Some(c) = b.cards.iter_mut().find(|c| c.win == h.win) {
                    let r = c.place.unwrap_or(c.home);
                    let _ = c.pic.go(now, px(r, b.scale), a.motion.follow());
                }
                return;
            }
            if on != h.on {
                return;
            }
            then = match (on, button) {
                (On::Card(h), Button::Middle) | (On::Cross(h), _) => {
                    wins::close(h);
                    Do::None
                }
                (On::Card(h), Button::Left) => Do::Go(h),
                (On::Desk(i), Button::Middle) | (On::Drop(i), _) if a.desks.all.len() > 1 => Do::Send(Cmd::Remove(a.desks.all[i].id)),
                (On::Desk(i), Button::Left) => Do::Desk(i),
                (On::Add, Button::Left) => Do::Send(Cmd::Add),
                (On::Nothing, _) => Do::Close,
                _ => Do::None,
            };
        });
        match then {
            Do::None => {}
            Do::Close => self.end_mission(None),
            Do::Go(h) => self.end_mission(Some(h)),
            Do::Desk(i) => self.enter_desk(i),
            Do::Send(c) => {
                let _ = self.desks_to().send(c);
                self.after(Tick::Windows, 150);
            }
        }
    }
    fn mission_key(&mut self, k: VIRTUAL_KEY) {
        let Some(m) = &self.mission else { return };
        // The screen with the chosen one, or the one with the pointer.
        let here = self.here();
        let n = m.boards.iter().position(|b| m.at.is_some_and(|h| b.card(h).is_some())).or_else(|| m.boards.iter().position(|b| b.id == here)).unwrap_or(0);
        let ctrl = win::held(VK_CONTROL);
        match k {
            VK_ESCAPE => return self.end_mission(None),
            VK_LEFT | VK_RIGHT if ctrl => {
                let to = if k == VK_LEFT { self.desks.at.checked_sub(1) } else { Some(self.desks.at + 1).filter(|i| *i < self.desks.all.len()) };
                if let Some(i) = to {
                    self.enter_desk(i);
                }
                return;
            }
            VK_RETURN => {
                let to = m.at;
                return self.end_mission(to);
            }
            VK_DELETE => {
                if let Some(h) = m.at {
                    wins::close(h);
                }
                return;
            }
            _ => {}
        }
        let to = match k {
            VK_LEFT => Some((-1.0, 0.0)),
            VK_RIGHT => Some((1.0, 0.0)),
            VK_UP => Some((0.0, -1.0)),
            VK_DOWN => Some((0.0, 1.0)),
            VK_TAB => None,
            VK_SPACE => Some((0.0, 0.0)),
            _ => return,
        };
        let back = win::held(VK_SHIFT);
        self.with_board(n, |a, m, b| {
            let now = Instant::now();
            let all: Vec<(isize, Rect)> = b.cards.iter().filter_map(|c| Some((c.win, c.place?))).collect();
            if all.is_empty() {
                return;
            }
            let at = m.at.and_then(|h| all.iter().position(|c| c.0 == h));
            let home = |b: &mut Board, h: isize| {
                let k = b.scale;
                if let Some(c) = b.cards.iter_mut().find(|c| c.win == h) {
                    if let Some(r) = c.place {
                        let _ = c.pic.go(now, px(r, k), a.motion.follow());
                    }
                }
            };
            if to == Some((0.0, 0.0)) {
                // A closer look, and back.
                let Some(h) = m.at else { return };
                m.large = !m.large;
                let _ = b.mark(a, None, now);
                if m.large {
                    let k = b.scale;
                    let Some(ctx) = a.screens.iter().find(|s| s.m.id == b.id).map(|s| s.ctx) else { return };
                    let room = b.room(&a.st, ctx, b.strip() - b.top);
                    if let Some(c) = b.cards.iter_mut().find(|c| c.win == h) {
                        let r = px(c.home, 1.0 / k);
                        let s = (room.w / r.w).min(room.h / r.h).min(1.0);
                        let _ = b.stage.order(&c.pic, None);
                        let _ = c.pic.go(now, px(room.center(r.w * s, r.h * s), k), a.motion.spread());
                    }
                } else {
                    home(b, h);
                    let _ = b.mark(a, Some(h), now);
                }
                return;
            }
            if std::mem::take(&mut m.large) {
                if let Some(h) = m.at {
                    home(b, h);
                }
            }
            let i = match to {
                Some(d) => mission::next(&all.iter().map(|c| c.1).collect::<Vec<_>>(), at, d),
                None => Some(at.map_or(0, |i| if back { (i + all.len() - 1) % all.len() } else { (i + 1) % all.len() })),
            };
            m.at = i.map(|i| all[i].0);
            let _ = b.mark(a, m.at, now);
        });
    }
}
