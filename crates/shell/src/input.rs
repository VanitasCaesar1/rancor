//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::layout;
use crate::overlay::{Cargo, Panel, Side, Slot};
use crate::state::*;
use crate::surface::{Place, Poke};
use crate::ui::Role;
use crate::uia::Ask;
use crate::views::topic;
use crate::win::{self, Button, Ev, Look};
use rancor_core::color::TINT;
use rancor_core::config::{Edge, Island, Piece, Stack, GROWTH, ICON};
use rancor_core::dock::{Line, Thing};
use rancor_core::edit::{Move, TextBox};
use rancor_core::i18n::tr;
use rancor_core::layout::{drop_index, move_item};
use rancor_core::{rect, Rect};
use rancor_platform::{audio, clipboard, keys, util, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    None,
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        label: String,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<Take>,
    },
    /// The slider and its box, and whether it is one of the thick ones.
    Slide(Slide, Rect, bool),
    Text(Field, Slot),
    /// An app or a folder being moved along the bar, on which screen, and whether it was one that stays there.
    App(String, isize, bool),
    Island(Island),
    /// The dock gets larger or smaller: its size and the pointer's place across it at the start.
    Edge {
        size: f32,
        from: f32,
    },
    /// A menu opened by pressing. Dragging on to something in it and letting go there chooses that.
    Menu(Instant, f32, f32),
    /// A window hanging on the pointer by its picture.
    Window,
    /// A widget of the desktop: where it was pressed, where in it that is, and whether it moves by now.
    Low(Piece, (f32, f32), (f32, f32), bool),
}

/// Something of ours that other programs can have.
#[derive(Clone, Debug)]
pub enum Take {
    Stash(u64),
    File(String),
}
/// What happens to files from other programs when they are let go in the dock.
#[derive(Clone, Debug, PartialEq)]
pub enum Over {
    /// The app opens them.
    App(String),
    /// They go into the folder.
    Stack(String),
    Bin,
    /// They get a place of their own: among the apps, or among the folders.
    NewApp(usize),
    NewStack(usize),
}
/// How far out of the dock the pointer has to be for the others to close the gap, and for letting go to remove it.
const OUT: f32 = 40.0;
const GONE: f32 = 100.0;

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 9.0;
const TAKE_DRAG: f32 = 6.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 92.0;

impl App {
    fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win || s.low.as_ref().is_some_and(|l| l.input == win))
    }
    /// The same for where the pointer is, which may be on the desktop below the windows.
    fn reach(&mut self, win: isize) -> Option<usize> {
        let n = self.index(win)?;
        self.under = win;
        self.screens[n].lower = self.screens[n].input != win;
        Some(n)
    }

    pub fn input(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                self.corner = None;
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && (!self.run.hands_off || self.run.pointer) && self.under == h {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                    }
                }
            }
            Ev::Press(h, b, x, y) => self.press(h, b, x, y),
            Ev::Release(h, b, x, y) => self.release(h, b, x, y),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::Wheel(h, d, x, y) => self.wheel(h, d, x, y),
            Ev::Key(k) => self.key_down(k),
            Ev::Char(c) => self.typed(c),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        // What is full screen has the edge to itself: a video has buttons there, and in a game the
        // pointer goes anywhere without being seen.
        if self.screens[n].side == Side::Here || self.waiting(Tick::Reveal) || self.covered.contains(&self.screens[n].m.id) {
            return;
        }
        // The menu bar is still there and has nothing to do with the dock.
        if self.st.mac() && self.depth(&self.screens[n]).is_none_or(|d| d > crate::app::AT_EDGE) {
            return;
        }
        // Whoever only overshoots a button down there does not want the bar.
        self.after(Tick::Reveal, 130);
    }
    /// Does the pointer arrive in a corner that does something?
    fn in_corner(&mut self, n: usize, x: i32, y: i32) -> bool {
        let m = &self.screens[n].m;
        let end = |v: i32, all: i32| if v <= 1 { Some(0) } else { (v >= all - 2).then_some(1) };
        let at = end(x, m.w).zip(end(y, m.h)).map(|(r, low)| r + 2 * low);
        let was = std::mem::replace(&mut self.corner, at);
        let Some(i) = at.filter(|_| at != was && matches!(self.grab, Grab::None) && !self.covered.contains(&m.id)) else { return false };
        use rancor_core::config::Corner::*;
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match self.st.cfg.bar.corners[i] {
            Off => return false,
            Search => toggle(self, What::Start),
            Home => toggle(self, if self.st.mac() { What::Centre } else { What::Home }),
            Quick => toggle(self, What::Quick(crate::state::Quick::Main)),
            Windows => self.toggle_mission(None),
            _ if self.run.hands_off => {}
            Desktop => keys::send(&[VK_LWIN], VK_D),
            Lock => util::session::lock(),
        }
        true
    }
    fn moved(&mut self, h: isize, x: i32, y: i32) {
        let Some(n) = self.reach(h) else { return };
        self.last = (self.screens[n].m.x + x, self.screens[n].m.y + y);
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        if self.in_corner(n, x, y) {
            return;
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].point(x, y);
        match &self.grab {
            Grab::Menu(..) => self.point(n, Some((x, y))),
            Grab::None => {
                self.point(n, Some((x, y)));
                self.point_clip();
                self.point_emoji();
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(id), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (id, slot, place, scale) = (id.clone(), *slot, *place, self.screens[n].scale);
                    self.grab = Grab::None;
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    match id {
                        Take::Stash(id) => self.take_out(id, scale),
                        Take::File(p) => self.take_file(p, scale),
                    }
                }
            }
            Grab::Press { slot, place, x: px, y: py, drag, button, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                match (slot, drag.clone()) {
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.cancel(Tick::Hold);
                        self.lens(n, None);
                        if key.starts_with("line:") {
                            self.grab = Grab::Edge { size: self.st.cfg.bar.size, from: self.across(n, x, y) };
                        } else {
                            let stays = self.st.tasks.iter().any(|t| t.id == key && t.pinned);
                            self.grab = Grab::App(key, h, stays);
                            self.drag_app(n, x, y);
                        }
                    }
                    (Slot::Bar(i), None) if far > ISLAND_DRAG && *i != Island::Pill && !(self.st.mac() && i.fixed()) && self.shown.panel.is_none() => {
                        let i = *i;
                        let place = *place;
                        self.hide_tip();
                        self.squeeze(n, Slot::Bar(i), false);
                        self.feel(n, Slot::Bar(i), place, None);
                        self.grab = Grab::Island(i);
                        self.drag_island(n, i, x);
                    }
                    (Slot::Low(p), _) if far > ISLAND_DRAG => {
                        let (p, place, from) = (*p, *place, (*px, *py));
                        self.feel(n, Slot::Low(p), place, None);
                        self.hold_low(n, p, from);
                        self.moved(h, (x * self.screens[n].scale) as i32, (y * self.screens[n].scale) as i32);
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let (place, px, py) = (*place, *px, *py);
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Pop, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        let home = self.screens[n].nest(&self.st).unwrap_or_default();
                        self.feel(n, Slot::Pop, place, None);
                        self.close(false);
                        self.point(n, None);
                        // An earlier press does not count.
                        util::pressed(VK_ESCAPE);
                        self.grab = Grab::Window;
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - r.x, py - r.y), home, to: None });
                        self.haul();
                    }
                    _ => {}
                }
            }
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, x, true);
            }
            Grab::App(..) => self.drag_app(n, x, y),
            Grab::Edge { size, from } => {
                let to = (size + self.across(n, x, y) - from).clamp(ICON.0, ICON.1).round();
                if to != self.st.cfg.bar.size {
                    self.set(|c| c.bar.size = to);
                }
            }
            Grab::Island(i) => {
                let i = *i;
                self.drag_island(n, i, x);
            }
            Grab::Window => {}
            Grab::Low(p, from, grip, on) => {
                let (p, grip) = (*p, *grip);
                if *on || (x - from.0).hypot(y - from.1) > ISLAND_DRAG {
                    if !*on {
                        // From now on nobody looks for a place of their own any more.
                        let ctx = self.screens[n].ctx;
                        let all = layout::widgets(&self.st, ctx, None);
                        self.keep_low(ctx, &all);
                        self.screens[n].hold_piece(p, true, self.motion);
                    }
                    self.grab = Grab::Low(p, (x, y), grip, true);
                    self.shown.piece = Some((p, (x - grip.0, y - grip.1)));
                    self.dirty |= topic::PILL;
                }
            }
        }
    }
    fn hold_low(&mut self, n: usize, p: Piece, at: (f32, f32)) {
        let Some(r) = self.screens[n].surface(Slot::Low(p)).map(|s| s.rect) else { return };
        self.hide_tip();
        self.grab = Grab::Low(p, at, (at.0 - r.x, at.1 - r.y), false);
    }
    /// It stays where it is let go.
    fn drop_low(&mut self, n: usize, p: Piece) {
        let Some((_, (x, y))) = self.shown.piece.take() else { return };
        self.screens[n].hold_piece(p, false, self.motion);
        let ctx = self.screens[n].ctx;
        let mut all = layout::widgets(&self.st, ctx, Some((p, (x, y))));
        let others: Vec<Rect> = all.iter().filter(|a| a.0 != p).map(|a| a.1).collect();
        if let Some(me) = all.iter_mut().find(|a| a.0 == p) {
            me.1 = rancor_core::desk::land(me.1, &others, layout::ground(&self.st, ctx));
        }
        self.keep_low(ctx, &all);
    }
    fn keep_low(&mut self, ctx: crate::ui::Ctx, all: &[(Piece, Rect)]) {
        let v = layout::kept(&self.st, ctx, all);
        self.set(|c| c.desktop.widgets.iter_mut().for_each(|w| w.at = v.iter().find(|a| a.piece == w.piece).and_then(|a| a.at)));
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || !wins::exists(c.win) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(&self.st, x, y).is_some()
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.to = if back { None } else { wins::landing(c.win, x, y) };
        self.shown.cargo = Some(c);
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), None, 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?))) else { return };
        if wins::move_to(win, &to) {
            if !self.run.hands_off {
                wins::front(win);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it."));
        }
    }

    /// The pointer is at a point of screen `n`, or has left it.
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let hit = at.and_then(|(x, y)| self.screens[n].hit(&self.st, x, y)).map(|(s, p)| (win, s, p));
        let before = std::mem::replace(&mut self.pointer, at.map(|(x, y)| (win, x, y)));
        let over_apps = matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        self.lens(n, at.filter(|_| over_apps));
        if hit == self.hover {
            return;
        }
        let was = std::mem::replace(&mut self.hover, hit);
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, None));
                if let Slot::Bar(i) = slot {
                    self.screens[k].lift(&self.st, i, false, self.motion);
                }
                if k != n {
                    self.lens(k, None);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
            if let (Slot::Bar(i), true) = (slot, was.is_none_or(|w| (w.0, w.1) != (win, slot))) {
                self.screens[n].lift(&self.st, i, true, self.motion);
                if i == Island::Menu {
                    // Some get their menus late, or change them.
                    self.read_titles();
                }
                if let (Island::Pill, Some(s)) = (i, self.screens[n].surface(slot)) {
                    s.page.pass_title();
                }
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        win::pointer(match &spot {
            Some(s) if s.role == Role::Field => Look::Text,
            Some(s) if s.drag.as_ref().is_some_and(|d| d.starts_with("line:")) => {
                if self.st.cfg.bar.side.upright() {
                    Look::Wide
                } else {
                    Look::Tall
                }
            }
            _ => Look::Arrow,
        });
        self.peek(spot.as_ref().and_then(|s| if let Act::Stack(p) = &s.act { Some(p.clone()) } else { None }));
        // From one open menu to the next, as long as one of them is open.
        if let (Some(Panel { what: What::Menu(open), .. }), Some(Act::Open(What::Menu(m)))) = (&self.shown.menu, spot.as_ref().map(|s| &s.act)) {
            if open.hangs() && m.hangs() && open != m {
                let x = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map_or(0.0, |s| s.1.x);
                let (m, on) = (m.clone(), self.screens[n].m.id);
                return self.hang_menu(m, on, x);
            }
        }
        self.point_line(n, hit.map(|h| (h.1, h.2)));
        // Pointing chooses in the switcher.
        if let (Some(What::Switcher), Some(Act::Window(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                self.st.selected = i;
                self.dirty |= topic::VIEW;
            }
        }
        // In the results too, but only when it was moved: they also change under a pointer at rest.
        if let (Some(Act::Result(i)), Some((_, x, y)), true) = (spot.as_ref().map(|s| &s.act), self.pointer, before != self.pointer) {
            self.aim = Some((*i, x, y));
            self.later(Tick::Aim, 90);
        }
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// The icons of the bar grow where the pointer is. While a menu is open they stay as they are, and while something
    /// is dragged or what is in a folder is on show, they are at rest.
    fn lens(&mut self, n: usize, at: Option<(f32, f32)>) {
        if self.shown.menu.is_some() && self.st.mac() {
            return;
        }
        let rest = matches!(self.panel(), Some(What::Stack(..))) || matches!(self.grab, Grab::App(..) | Grab::Edge { .. });
        self.screens[n].magnify(&self.st, at.filter(|_| !rest), self.motion);
    }

    /// Choose the result pointed at. Not while the pointer is on its way across the list to the actions at the right.
    pub fn aimed(&mut self) {
        let Some((i, x, y)) = self.aim.take() else { return };
        let on = self.hover.and_then(|(w, s, p)| self.screens[self.index(w)?].spot(s, p?)).is_some_and(|(s, _)| matches!(s.act, Act::Result(n) if n == i));
        if !on || i >= self.st.results.len() || i == self.st.selected {
            return;
        }
        if let Some((_, to, down)) = self.pointer {
            if to - x > 6.0_f32.max((down - y).abs() * 0.5) {
                self.aim = Some((i, to, down));
                return self.later(Tick::Aim, 90);
            }
        }
        self.st.selected = i;
        self.dirty |= topic::SEARCH;
    }

    /// The pointer goes over the lines of a menu. What is behind one comes out when it rests there, and what came out of
    /// another stays for a moment, as the way to it often leads over the lines in between.
    fn point_line(&mut self, n: usize, hit: Option<(Slot, Option<Place>)>) {
        let Some((slot @ (Slot::Menu | Slot::Sub), place)) = hit.filter(|_| self.shown.menu.is_some()) else { return };
        if slot == Slot::Sub {
            // It has arrived.
            self.fly = None;
            return self.cancel(Tick::Fly);
        }
        let line = place.and_then(|p| self.screens[n].spot(slot, p)).and_then(|(s, r)| if let Act::Sub(m) = &s.act { Some((m.clone(), r)) } else { None });
        if self.fly.as_ref().is_some_and(|f| f.1.as_ref().map(|f| &f.0) == line.as_ref().map(|l| &l.0)) {
            return;
        }
        let open = self.shown.sub.is_some();
        self.fly = Some((slot, line));
        self.later(Tick::Fly, if open { 220 } else { 90 });
    }
    pub fn flown(&mut self) {
        let Some(monitor) = self.shown.menu.as_ref().map(|m| m.monitor) else { return };
        match self.fly.clone() {
            Some((slot, Some((m, r)))) => self.fly_out(m, monitor, slot, r),
            Some((_, None)) => {
                self.asked = None;
                if self.shown.sub.take().is_some() {
                    self.dirty |= topic::VIEW;
                }
            }
            None => {}
        }
    }
    /// Left and right in a menu: into what is behind the line and out again, or to the next menu of the bar.
    fn menu_aside(&mut self, right: bool) {
        let Some((n, slot)) = self.front() else { return };
        let on = self.focus.filter(|f| f.1 == slot).and_then(|f| self.screens[n].spot(slot, f.2)).map(|(s, r)| (s.act.clone(), r));
        if slot == Slot::Sub && !right {
            let line = self.shown.sub.take().map(|s| s.from);
            self.dirty |= topic::VIEW;
            // Back to the line it came out of.
            let p = self.screens[n]
                .surface(Slot::Menu)
                .and_then(|s| s.page.order().into_iter().find(|p| self.screens[n].spot(Slot::Menu, *p).is_some_and(|(_, r)| line.is_some_and(|l| (l.y - r.y).abs() < 1.0))));
            if let Some(p) = p {
                self.focus_on(n, Slot::Menu, p);
            }
            return;
        }
        if let (true, Some((Act::Sub(m), r))) = (right, on) {
            self.enter_sub = true;
            return self.fly_out(m, self.screens[n].m.id, slot, r);
        }
        let Some(What::Menu(open)) = self.shown.menu.as_ref().map(|m| m.what.clone()) else { return };
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Menu)).filter(|_| open.hangs()) else { return };
        let all: Vec<(Menu, f32)> = s
            .page
            .order()
            .into_iter()
            .filter_map(|p| match self.screens[n].spot(Slot::Bar(Island::Menu), p)? {
                (crate::ui::Spot { act: Act::Open(What::Menu(m)), .. }, r) if m.hangs() => Some((m.clone(), r.x)),
                _ => None,
            })
            .collect();
        let Some(i) = all.iter().position(|a| a.0 == open) else { return };
        let (m, x) = all[(i + if right { 1 } else { all.len() - 1 }) % all.len()].clone();
        self.hang_menu(m, self.screens[n].m.id, x);
    }

    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        self.hide_tip();
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| self.depth(s).is_some_and(|d| d <= crate::app::AT_EDGE));
        let dock = self.st.mac() && matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        let rest = match (calling, dock) {
            (true, _) => 1000,
            (_, true) => 130,
            _ => 450,
        };
        let windows = match &spot {
            // The dock only says what it is; all windows are in the menu.
            _ if dock => None,
            Some((Act::App(id), _)) if matches!(hit, Some((_, Slot::Bar(_), _))) => self.st.tasks.iter().find(|t| t.id == *id).filter(|t| !t.windows.is_empty()).map(|t| t.id.clone()),
            _ => None,
        };
        let isle = self.st.island() && matches!(hit, Some((_, Slot::Bar(Island::Pill | Island::Second), Some(_))));
        if isle && self.shown.panel.is_none() && self.shown.menu.is_none() && self.can_peek() {
            // It has swollen already; now whoever stays wants to see more.
            return self.after(Tick::Tip, 170);
        }
        if self.soft {
            let over_it =
                matches!(hit, Some((_, s, _)) if s == Slot::Pop || matches!(s, Slot::Bar(i) if self.shown.panel.as_ref().is_some_and(|p| crate::overlay::grows_from(&self.st, &p.what) == Some(i))));
            match (&windows, self.panel()) {
                (Some(a), Some(What::Windows(b))) if a == b => self.cancel(Tick::Unhover),
                // From one app to the next without waiting.
                (Some(_), Some(What::Windows(_))) => {
                    self.cancel(Tick::Unhover);
                    self.after(Tick::Tip, 60);
                }
                _ if over_it => self.cancel(Tick::Unhover),
                _ => self.after(Tick::Unhover, 260),
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.after(Tick::Tip, rest);
            }
        } else if self.shown.panel.is_none() && matches!(spot, Some((Act::Open(What::Shot), _))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() || windows.is_none() && spot.is_some_and(|s| s.1.is_some()) {
            self.after(Tick::Tip, rest);
        }
    }
    /// Does the island open when it is pointed at? Not while it says something that has a use of its own.
    fn can_peek(&self) -> bool {
        let own = matches!(self.st.pill(), Pill::Call | Pill::Toast | Pill::Shot | Pill::Code) || matches!(&self.st.flash, Some((Flash::Loaded(_), _)));
        self.st.cfg.island.peek && !own
    }
    pub fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_), false) = (&s.act, slot, self.st.mac()) {
            if self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                if self.soft || self.shown.panel.is_none() {
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if self.st.island() && matches!(slot, Slot::Bar(Island::Pill | Island::Second)) && self.can_peek() && !self.soft {
            if self.shown.panel.is_none() {
                if let (Slot::Bar(Island::Second), l @ Some(_)) = (slot, self.st.second()) {
                    self.st.first = l;
                }
                self.open_soft(What::Live, mon, r);
            }
            return;
        }
        if matches!(s.act, Act::Open(What::Shot)) && self.shown.panel.is_none() {
            return self.open_soft(What::Shot, mon, r);
        }
        if let Some(t) = s.tip.filter(|t| !t.is_empty() && (slot != Slot::Bar(Island::Apps) || self.st.cfg.bar.labels)) {
            if self.soft {
                self.close(false);
            }
            let what = if self.st.mac() && slot == Slot::Bar(Island::Apps) { What::Label(t) } else { What::Tip(t) };
            self.shown.tip = Some(Panel { what, monitor: mon, from: r });
            self.dirty |= topic::VIEW;
        }
    }

    fn press(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.reach(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        let (x, y) = self.screens[n].point(x, y);
        self.point(n, Some((x, y)));
        self.hide_tip();
        self.show_focus(None);
        let hit = self.screens[n].hit(&self.st, x, y);
        if self.shown.menu.is_some() && !matches!(hit, Some((Slot::Menu | Slot::Sub, _))) {
            self.close_menu();
            // The menu was in the way of whatever is under it: this click only closed it.
            return;
        }
        let Some((slot, place)) = hit else { return };
        if let Slot::Low(p) = slot {
            if self.shown.panel.is_some() {
                self.close(false);
            }
            let act = place.and_then(|a| self.screens[n].spot(slot, a)).map(|(s, _)| s.act.clone());
            match (button, act) {
                (Button::Right, _) => return self.open_menu(What::Menu(Menu::Piece(p)), self.screens[n].m.id, x, y),
                // Nothing can be typed down there, so what is written goes into the list itself.
                (Button::Left, Some(Act::Field(f))) => {
                    self.open(What::Home, Some(self.screens[n].m.id), None);
                    self.st.tab = if f == Field::Todo { Tab::Todo } else { Tab::All };
                    self.set_field(Some(f));
                    self.dirty |= topic::VIEW;
                    return;
                }
                (Button::Left, None) => {
                    win::capture(Some(h));
                    return self.hold_low(n, p, (x, y));
                }
                (Button::Middle, _) => return,
                _ => {}
            }
        }
        let Some((spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            // Between the things of a fan there is the desktop.
            if slot == Slot::Pop
                && matches!(self.panel(), Some(What::Stack(..)))
                && self.screens[n].surface(slot).is_some_and(|s| crate::surface::Surface::coat(&self.st, &s.what) == rancor_compose::Coat::Bare)
            {
                return self.close(true);
            }
            // On an empty part of the bar the right button still means the bar's menu.
            if self.is_island(n, slot) && button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar), self.screens[n].m.id, x, y);
            } else {
                self.set_field(self.home_field());
            }
            return;
        };
        let place = place.unwrap();
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        win::capture(Some(h));
        // What hangs from the menu bar is there as soon as the button is down, and so are the menus of the dock.
        let at_once = match (button, slot) {
            _ if !self.st.mac() => None,
            (Button::Left, Slot::Bar(Island::Menu)) => matches!(spot.act, Act::Open(What::Menu(_))).then_some(&spot.act),
            (Button::Left, Slot::Bar(Island::Status | Island::Pill)) => matches!(spot.act, Act::Toggle(_)).then_some(&spot.act),
            (Button::Right, Slot::Bar(Island::Apps)) => matches!(spot.alt, Act::Open(What::Menu(_))).then_some(&spot.alt),
            _ => None,
        };
        if let Some(act) = at_once {
            self.grab = Grab::Menu(Instant::now(), x, y);
            self.cancel(Tick::Hold);
            return self.act(act.clone(), At { monitor: self.screens[n].m.id, slot, from: r, x, y });
        }
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                self.st.sliding = Some(s.clone());
                self.slide(s, r, thick, x);
                Grab::Slide(s.clone(), r, thick)
            }
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, x, win::held(VK_SHIFT));
                Grab::Text(*f, slot)
            }
            _ => {
                if button == Button::Left && matches!(slot, Slot::Bar(_)) {
                    self.squeeze(n, slot, true);
                    // Holding it down is another way to the menu.
                    if self.st.mac() && slot == Slot::Bar(Island::Apps) && !matches!(spot.alt, Act::None) {
                        self.later(Tick::Hold, 500);
                    }
                }
                self.feel(n, slot, place, Some((x, y)));
                Grab::Press { win: h, slot, place, label: spot.label.clone(), button, x, y, drag: spot.drag.clone(), take: spot.take.map(Take::Stash).or(spot.file.clone().map(Take::File)) }
            }
        };
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The glass gives way a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps && !self.st.mac());
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |_, s| s.glass.press(down, on));
        }
    }

    fn release(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.reach(h) else { return };
        if matches!(self.grab, Grab::Window) {
            self.moved(h, x, y);
        }
        self.cancel(Tick::Hold);
        let (x, y) = self.screens[n].point(x, y);
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        win::capture(None);
        match grab {
            Grab::Press { win, slot, place, label, button: b, .. } if win == h && b == button => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
                let hit = self.screens[n].hit(&self.st, x, y);
                let Some((spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || spot.label != label {
                    return;
                }
                let at = At { monitor: self.screens[n].m.id, slot, from, x, y };
                match button {
                    Button::Left if self.st.mac() && slot == Slot::Bar(Island::Apps) => self.clicked(spot.act, at),
                    Button::Left => self.act(spot.act, at),
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            self.st.selected = i;
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match (&spot.alt, slot) {
                            (Act::None, _) if self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar)),
                            (Act::TrayMenu(i), _) if win::held(VK_SHIFT) => match self.st.tray.get(*i).map(rancor_platform::tray::owner_pid) {
                                Some(p) if !rancor_platform::wins::is_shell(p) => Act::Open(What::Menu(Menu::Tray(p))),
                                _ => spot.alt,
                            },
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    Button::Middle => match spot.act {
                        Act::App(id) => self.act(Act::NewWindow(id), at),
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
            }
            // A click leaves the menu open. Whoever held the button on the way chooses by letting go.
            Grab::Menu(since, px, py) if since.elapsed() > Duration::from_millis(350) || (x - px).hypot(y - py) > 24.0 => match self.screens[n].hit(&self.st, x, y) {
                Some((slot @ (Slot::Menu | Slot::Sub), place)) => {
                    if let Some((spot, from)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) {
                        self.act(spot.act, At { monitor: self.screens[n].m.id, slot, from, x, y });
                    }
                }
                Some((Slot::Bar(_), Some(_))) => {}
                _ if self.shown.menu.is_some() => self.close_menu(),
                _ => {}
            },
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, ..) => self.drop_app(n, &id, Some((x, y))),
            Grab::Edge { .. } => self.after(Tick::Restyle, 0),
            Grab::Island(..) => {
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => self.drop_window(),
            Grab::Low(p, ..) => self.drop_low(n, p),
            _ => {}
        }
        self.point(n, Some((x, y)));
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        self.cancel(Tick::Hold);
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                }
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::Edge { .. } => self.after(Tick::Restyle, 0),
            Grab::App(id, win, _) => {
                if let Some(n) = self.index(win) {
                    self.drop_app(n, &id, None);
                }
            }
            Grab::Island(..) => {
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Low(p, ..) => {
                if let Some(n) = self.screens.iter().position(|s| s.low.is_some()) {
                    self.drop_low(n, p);
                }
            }
            Grab::Text(..) | Grab::Menu(..) => {}
        }
    }

    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h) } else { (x - r.x) / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
                self.dirty |= topic::SOUND;
            }
            Slide::App(exe) => {
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                }
                let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = self.to.light.send(rancor_platform::power::Cmd::Set(*m, v));
                self.dirty |= topic::SOUND;
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::MEDIA;
                }
            }
            Slide::Tint => self.set(|c| c.look.tint = TINT.0 + (TINT.1 - TINT.0) * v),
            Slide::Dock => self.set(|c| c.bar.size = (ICON.0 + (ICON.1 - ICON.0) * v).round()),
            Slide::Growth => self.set(|c| c.bar.growth = GROWTH.0 + (GROWTH.1 - GROWTH.0) * v),
            Slide::Pointer => self.st.sys.input.speed = 1 + (v * 19.0).round() as u32,
            Slide::Repeat => self.st.sys.input.repeat = (v * 31.0).round() as u32,
        }
        if matches!(s, Slide::Pointer | Slide::Repeat) {
            self.dirty |= topic::VIEW;
            // With the keyboard there is no button to let go of.
            if !matches!(self.grab, Grab::Slide(..)) {
                self.slide_end(s);
            }
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        self.st.sliding = None;
        if matches!(s, Slide::Dock | Slide::Growth) {
            // Pictures as sharp as the new size needs.
            self.after(Tick::Restyle, 0);
        }
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(t)) = (s, &self.st.track) {
            let _ = self.to.media.send(rancor_platform::media::Cmd::Seek(t.position));
        }
        if matches!(s, Slide::Pointer | Slide::Repeat) && !self.run.hands_off {
            crate::jobs::system(&self.link, Some(rancor_platform::system::Do::Input(self.st.sys.input.clone())));
        }
    }

    /// How far a point is from the edge of the screen that the dock stands on.
    fn across(&self, n: usize, x: f32, y: f32) -> f32 {
        let c = self.screens[n].ctx;
        match self.st.edge(Island::Apps) {
            Edge::Bottom => c.h - y,
            Edge::Top => y,
            Edge::Left => x,
            Edge::Right => c.w - x,
        }
    }
    /// Something of the bar follows the pointer, and the others make room. In a dock it can also be pulled out.
    fn drag_app(&mut self, n: usize, x: f32, y: f32) {
        let Grab::App(id, _, stays) = &self.grab else { return };
        let (id, stays) = (id.clone(), *stays);
        let scale = self.screens[n].scale;
        let mac = self.st.mac();
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, x - s.rect.x, mac.then_some(y - s.rect.y), scale)
        });
        if mac {
            return self.drag_thing(n, &id, stays, x, y);
        }
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, p.r.cx() + s.rect.x))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to != from {
            let place = |st: &State, k: &str| st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&self.st, &id), place(&self.st, &centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                self.windows();
            }
        }
    }
    fn drag_thing(&mut self, n: usize, id: &str, stays: bool, x: f32, y: f32) {
        let ctx = self.screens[n].ctx;
        let d = layout::dock(&self.st, ctx);
        let deep = self.across(n, x, y) - d.h - layout::DOCK_GAP;
        let lifted = (deep > OUT).then(|| id.to_string());
        if self.st.lifted != lifted {
            self.st.lifted = lifted;
            self.dirty |= topic::APPS;
        }
        // Whoever lets go here is told what that does.
        let word = (deep > GONE && self.removable(id, stays)).then(|| What::Label(tr("Remove").into()));
        if word.is_some() || self.shown.tip.is_some() {
            let monitor = self.screens[n].m.id;
            let half = d.icon / 2.0;
            self.shown.tip = word.map(|what| Panel { what, monitor, from: rect(x - half, y - half, d.icon, d.icon) });
            self.dirty |= topic::VIEW;
        }
        if self.st.lifted.is_some() {
            return;
        }
        let Some(r) = self.screens[n].island(Island::Apps) else { return };
        let at = d.along(x - r.x, y - r.y);
        let cells = layout::cells(&self.st, &d);
        let mid = |a: f32| a + d.slot / 2.0;
        if let Some(path) = id.strip_prefix("stack:") {
            let to = cells.iter().filter(|(t, a)| matches!(t, Thing::Stack(i) if self.st.cfg.bar.stacks[*i].path != path) && mid(*a) < at).count();
            let Some(from) = self.st.cfg.bar.stacks.iter().position(|s| s.path == path) else { return };
            if to != from {
                self.set(|c| {
                    let k = c.bar.stacks.remove(from);
                    c.bar.stacks.insert(to.min(c.bar.stacks.len()), k);
                });
            }
            return;
        }
        let others: Vec<(String, bool, f32)> = cells
            .iter()
            .filter_map(|(t, a)| if let Thing::App(i) = t { Some((&self.st.tasks[*i], mid(*a))) } else { None })
            .filter(|(t, _)| t.id != id)
            .map(|(t, m)| (t.id.clone(), t.pinned, m))
            .collect();
        let line = cells.iter().find(|(t, _)| *t == Thing::Line(Line::Apps)).map(|l| l.1);
        let before = others.iter().filter(|o| o.2 < at).count();
        let kept = others.iter().filter(|o| o.1).count();
        // Over the part of those that stay, it is going to stay too.
        let stay = stays || before < kept || before == kept && line.is_some_and(|l| at < l);
        let to = if stay { before.min(kept) } else { before.max(kept) };
        let is = self.st.tasks.iter().find(|t| t.id == id).is_some_and(|t| t.pinned);
        let was = self.st.tasks.iter().filter(|t| t.id != id).count();
        let now = self.st.tasks.iter().position(|t| t.id == id).unwrap_or(was);
        if to == now && stay == is {
            return;
        }
        let order = &mut self.st.order;
        order.retain(|o| o != id);
        let place = |o: &[String], k: &str| o.iter().position(|x| x == k);
        let i = match others.get(to).filter(|o| o.1 == stay).and_then(|o| place(order, &o.0)) {
            Some(i) => i,
            None => to.checked_sub(1).and_then(|k| place(order, &others[k].0)).map_or(order.len(), |i| i + 1),
        };
        order.insert(i, id.into());
        if stay != is {
            let mut v = self.st.pins().to_vec();
            v.retain(|p| p != id);
            if stay {
                v.push(id.into());
            }
            self.set(|c| c.bar.pins = Some(v));
        }
        self.windows();
        self.dirty |= topic::APPS;
    }
    /// Does it leave the dock when it is let go far away from it?
    fn removable(&self, id: &str, stays: bool) -> bool {
        id.starts_with("stack:") || stays || self.st.tasks.iter().any(|t| t.id == id && t.windows.is_empty())
    }
    /// `at`: where it was let go, if the user did that.
    fn drop_app(&mut self, n: usize, id: &str, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.dirty |= topic::APPS;
        self.st.lifted = None;
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
        let far = at.filter(|_| self.st.mac()).is_some_and(|(x, y)| self.across(n, x, y) - layout::dock(&self.st, self.screens[n].ctx).h - layout::DOCK_GAP > GONE);
        if far {
            if let Some(path) = id.strip_prefix("stack:") {
                return self.set(|c| c.bar.stacks.retain(|s| s.path != path));
            }
            self.st.lately.retain(|l| l != id);
            let mut v = self.st.pins().to_vec();
            v.retain(|p| p != id);
            if v != self.st.pins() {
                self.set(|c| c.bar.pins = Some(v));
            }
            return self.windows();
        }
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o)).cloned().collect();
        if pins != self.st.pins() {
            self.set(|c| c.bar.pins = Some(pins));
        }
    }
    /// The button has been down on something in the dock for a while.
    pub fn held(&mut self) {
        let Grab::Press { win, slot, place, x, y, .. } = &self.grab else { return };
        let (win, slot, place, x, y) = (*win, *slot, *place, *x, *y);
        let Some(n) = self.index(win) else { return };
        let Some((s, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        // Still held, it can go on to something in the menu.
        self.grab = Grab::Menu(Instant::now(), x, y);
        self.feel(n, slot, place, None);
        self.act(s.alt, At { monitor: self.screens[n].m.id, slot, from, x, y });
    }
    /// A click in the dock. Keys held with it make it mean something else, as on a Mac.
    fn clicked(&mut self, act: Act, at: At) {
        let (ctrl, alt, shift) = (win::held(VK_CONTROL), win::held(VK_MENU), win::held(VK_SHIFT));
        match act {
            Act::App(id) if ctrl && alt => {
                self.act(Act::HideOthers(id.clone()), at);
                self.act(Act::App(id), at)
            }
            Act::App(id) if ctrl => {
                let to = crate::search::place(&self.st, &id).map_or(Act::App(id), |p| p.2);
                self.act(to, at)
            }
            Act::App(id) if alt => {
                if self.st.front().is_some_and(|f| f != id) {
                    self.act(Act::Hide(String::new()), at);
                }
                self.act(Act::App(id), at)
            }
            Act::App(id) if shift => self.act(Act::NewWindow(id), at),
            Act::Stack(p) if ctrl => self.act(Act::Url(self.st.folder(&p)), at),
            act => self.act(act, at),
        }
    }
    fn drag_island(&mut self, n: usize, i: Island, x: f32) {
        self.shown.held = Some((i, x));
        self.dirty |= topic::VIEW;
        // The first island to the right of the pointer comes after it.
        let next = self.screens[n].bar.iter().filter(|b| b.0 != i && b.1.rect.cx() > x).min_by(|a, b| a.1.rect.x.total_cmp(&b.1.rect.x)).map(|b| b.0);
        let mut order = self.st.cfg.bar.order.clone();
        order.retain(|o| *o != i);
        let at = next.and_then(|k| order.iter().position(|o| *o == k)).unwrap_or(order.len());
        order.insert(at, i);
        if order != self.st.cfg.bar.order {
            self.set(|c| c.bar.order = order);
        }
    }

    fn wheel(&mut self, h: isize, delta: i32, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let (x, y) = self.screens[n].point(x, y);
        let Some((slot, place)) = self.screens[n].hit(&self.st, x, y) else { return };
        let bar = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Pill | Island::Second | Island::Status) | What::Live));
        // Rolling over something in the dock shows what is in it, rolling back closes that.
        if self.st.mac() && slot == Slot::Bar(Island::Apps) {
            let open = matches!(self.panel(), Some(What::Windows(_) | What::Stack(..)));
            if delta < 0 && open {
                return self.close(true);
            }
            let Some((s, from)) = place.filter(|_| delta > 0 && !open).and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.act.clone(), r)) else { return };
            let at = At { monitor: self.screens[n].m.id, slot, from, x, y };
            match s {
                Act::App(id) if self.st.tasks.iter().any(|t| t.id == id && !t.windows.is_empty()) => self.act(Act::Windows(id), at),
                Act::Stack(p) => self.act(Act::Stack(p), at),
                _ => {}
            }
            return;
        }
        if bar {
            // Fine wheels send many small steps.
            self.turned += delta;
            let steps = self.turned / 60;
            if steps != 0 {
                self.turned -= steps * 60;
                self.volume(steps);
            }
            return;
        }
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            s.page.scroll(cx, &what, -delta as f32 / 120.0 * NOTCH, delta % 120 != 0)
        });
        self.hover = None;
        self.point(n, Some((x, y)));
        self.point_clip();
        self.point_emoji();
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        if steps > 0 {
            self.st.sound.muted = false;
        }
        self.volume_shown();
    }
    fn volume_shown(&mut self) {
        self.st.volume_until = Some(Instant::now() + Duration::from_millis(1500));
        self.dirty |= topic::SOUND | topic::PILL;
    }

    // Text.

    /// The field that has the caret when nothing else does.
    fn home_field(&self) -> Option<Field> {
        match self.panel()? {
            What::Start => Some(Field::Search),
            What::Clips => Some(Field::Clips),
            What::Emoji => Some(Field::Emoji),
            What::Activity => Some(Field::Activity),
            What::Messages => Some(if self.st.phone.who.is_some() { Field::Reply } else { Field::Talks }),
            What::Settings(_) => Some(Field::Settings),
            _ => None,
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.commit_field();
        self.st.field = f;
        if let Some(f) = f {
            self.st.drafts.entry(f).or_default();
        }
        self.dirty |= topic::EDIT;
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, x: f32, select: bool) {
        let Some((left, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.x + s.rect.x, q))) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(sh.char_at(&shown, size, 400, x - left), select);
        self.dirty |= topic::EDIT;
    }
    /// Typing into a field; `true` when it changed the text.
    fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        let t = self.st.drafts.entry(f).or_default();
        let before = t.text.clone();
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl => {
                let s = t.selected();
                // A password is never copied out.
                if !s.is_empty() && f != Field::WifiPassword {
                    clipboard::write(host, &clipboard::Clip::Text(s));
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(clipboard::Clip::Text(s)) = clipboard::read(host) {
                    t.insert(&s);
                }
            }
            _ => return false,
        }
        self.dirty |= topic::EDIT;
        self.st.drafts[&f].text != before
    }
    pub fn typed(&mut self, c: char) {
        if c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.shown.menu.is_some() {
            return;
        }
        if self.st.field.is_none() {
            self.set_field(self.home_field());
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        self.dirty |= topic::EDIT;
        self.edited(f);
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        match f {
            Field::Search => {
                (self.st.results, self.st.selected) = (crate::search::results(&self.st, self.st.draft(f)), 0);
                self.later(Tick::Files, 120);
                self.dirty |= topic::SEARCH;
            }
            Field::Town => self.later(Tick::Towns, 350),
            Field::Filter => self.filter_switcher(),
            Field::Clips => self.first_clip(),
            Field::Emoji => self.list_emoji(),
            Field::Activity => self.list_activity(),
            _ => {}
        }
    }

    // The keyboard.

    fn key_down(&mut self, k: u16) {
        let k = VIRTUAL_KEY(k);
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        if self.shown.panel.is_none() && self.shown.menu.is_none() {
            if let Some((w, Slot::Bar(Island::Apps), p)) = self.focus {
                self.dock_key(w, p, k);
            }
            return;
        }
        let menu = self.shown.menu.is_some();
        let searching = self.panel() == Some(&What::Start) && !self.st.draft(Field::Search).trim().is_empty();
        match k {
            VK_ESCAPE if menu => return self.close_menu(),
            VK_LEFT | VK_RIGHT if menu => return self.menu_aside(k == VK_RIGHT),
            VK_ESCAPE => {
                match self.st.field {
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Filter | Field::Clips | Field::Emoji | Field::Activity | Field::Talks) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    None if self.panel() == Some(&What::Home) && self.st.tab != Tab::All => self.act(Act::Tab(Tab::All), self.keyboard()),
                    _ => self.close(true),
                }
                return;
            }
            _ if self.clips_key(k, ctrl) || self.emoji_key(k, ctrl) || self.activity_key(k) => return,
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if searching && self.focus.is_none() => {
                let n = self.st.results.len().min(crate::views::start::ROWS);
                if n > 0 {
                    self.st.selected = (self.st.selected + if k == VK_UP { n - 1 } else { 1 }) % n;
                    self.dirty |= topic::SEARCH;
                }
                return;
            }
            VK_C if searching && ctrl && shift => {
                if let Some(act) = self.st.results.get(self.st.selected).and_then(|h| crate::search::by_keys(h, true, true, "C")) {
                    self.act(act, self.keyboard());
                }
                return;
            }
            VK_RETURN if self.focus.is_none() => {
                if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        match crate::search::by_keys(&h, ctrl, shift, crate::search::ENTER) {
                            Some(act) => self.act(act, self.keyboard()),
                            None => self.act(Act::Result(self.st.selected), self.keyboard()),
                        }
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                } else if let Some(What::Welcome(n)) = self.panel() {
                    let next = if *n < crate::views::welcome::LAST { Act::Open(What::Welcome(n + 1)) } else { Act::Close };
                    self.act(next, self.keyboard());
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => return self.press_focus(false),
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// The keyboard goes to the apps on the bar.
    fn dock_focus(&mut self) {
        self.close(false);
        let m = self.here();
        let Some(n) = self.screens.iter().position(|s| s.m.id == m) else { return };
        if self.screens[n].side != Side::Here {
            self.revealed = Some(m);
            self.look_around();
        }
        let win = self.screens[n].input;
        let front = wins::foreground();
        if !self.screens.iter().any(|s| s.input == front) {
            self.before = front;
        }
        if !self.run.hands_off {
            win::focus(win);
        }
        self.dock_go(win, Place::Chrome(0));
    }
    fn dock_go(&mut self, w: isize, p: Place) {
        self.show_focus(Some((w, Slot::Bar(Island::Apps), p)));
        let Some(n) = self.index(w) else { return };
        let tip = self.screens[n].spot(Slot::Bar(Island::Apps), p).and_then(|(s, r)| Some(Panel { what: What::Label(s.tip.clone()?), monitor: self.screens[n].m.id, from: r }));
        self.shown.tip = tip;
        self.dirty |= topic::VIEW;
    }
    fn dock_key(&mut self, w: isize, p: Place, k: VIRTUAL_KEY) {
        let Some(n) = self.index(w) else { return };
        let slot = Slot::Bar(Island::Apps);
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, String)> =
            s.page.order().into_iter().filter_map(|p| Some((p, s.page.spot(p)?))).filter(|(_, s)| !matches!(s.act, Act::None)).map(|(p, s)| (p, s.label.to_lowercase())).collect();
        let Some(i) = all.iter().position(|a| a.0 == p) else { return };
        let len = all.len();
        let edge = self.st.edge(Island::Apps);
        let (back, on, out) = match edge {
            Edge::Bottom => (VK_LEFT, VK_RIGHT, VK_UP),
            Edge::Top => (VK_LEFT, VK_RIGHT, VK_DOWN),
            Edge::Left => (VK_UP, VK_DOWN, VK_RIGHT),
            Edge::Right => (VK_UP, VK_DOWN, VK_LEFT),
        };
        let back = k == back || k == VK_TAB && win::held(VK_SHIFT);
        match k {
            _ if back => self.dock_go(w, all[(i + len - 1) % len].0),
            _ if k == on || k == VK_TAB => self.dock_go(w, all[(i + 1) % len].0),
            VK_HOME => self.dock_go(w, all[0].0),
            VK_END => self.dock_go(w, all[len - 1].0),
            VK_ESCAPE => {
                self.show_focus(None);
                self.hide_tip();
                if wins::exists(self.before) {
                    wins::activate(self.before);
                }
            }
            VK_RETURN | VK_SPACE => {
                self.hide_tip();
                self.press_focus(false);
                self.show_focus(None);
            }
            _ if k == out || k == VK_APPS || k == VK_F10 => {
                self.hide_tip();
                self.press_focus(true);
            }
            _ => {
                // A letter goes to the next one that begins with it.
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric()).and_then(|c| c.to_lowercase().next()) else { return };
                if let Some(j) = (1..=len).map(|j| (i + j) % len).find(|j| all[*j].1.starts_with(c)) {
                    self.dock_go(w, all[j].0);
                }
            }
        }
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.island(Island::Pill).or_else(|| s.island(Island::Status))).unwrap_or_default();
        At { monitor, slot: Slot::Pop, from: r, x: r.cx(), y: r.y }
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        if self.shown.sub.is_some() && self.focus.is_some_and(|f| f.1 == Slot::Sub) {
            return Some((n, Slot::Sub));
        }
        let slot = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().find(|s| self.screens[n].surface(*s).is_some());
        Some((n, slot.or_else(|| crate::overlay::grows_from(&self.st, &p.what).map(Slot::Bar))?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all = s.page.order();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.order().into_iter().filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        if f.is_none() && self.focus.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), None));
            }
        }
        self.focus = f;
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
            }
        }
        crate::uia::focused(self);
    }
    fn press_focus(&mut self, menu: bool) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        let act = if menu { s.alt } else { s.act };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from: r, x, y });
    }
    /// Arrow keys on a slider change it.
    fn nudge(&mut self, by: f32) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        self.slide_to(&s, (v + by).clamp(0.0, 1.0));
        self.slide_end(&s);
        true
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        if self.enter_sub {
            if let Some((n, p)) =
                self.shown.sub.as_ref().and_then(|s| self.screens.iter().position(|o| o.m.id == s.monitor)).and_then(|n| Some((n, *self.screens[n].surface(Slot::Sub)?.page.order().first()?)))
            {
                self.enter_sub = false;
                return self.focus_on(n, Slot::Sub, p);
            }
        }
        if std::mem::take(&mut self.focus_tray) && self.panel() == Some(&What::Quick(Quick::Main)) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.order().into_iter().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some((w, slot, p)) = self.focus {
            let there = self.index(w).is_some_and(|n| self.screens[n].spot(slot, p).is_some());
            self.show_focus(there.then_some((w, slot, p)));
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(&self.st, x, y).map(|(s, p)| (w, s, p));
                if hit == over {
                    self.lens(n, matches!(over, Some((_, Slot::Bar(Island::Apps), _))).then_some((x, y)));
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.input, r.x as i32, r.y as i32, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match k {
            Key::Tile(way, next) => {
                if self.shown.panel.is_none() && !self.run.hands_off {
                    rancor_platform::arrange::key(way, next);
                }
            }
            Key::Win => {
                if self.shown.panel.is_some() && !self.soft && self.panel() != Some(&What::Start) {
                    self.close(true)
                } else {
                    toggle(self, What::Start)
                }
            }
            Key::Search => toggle(self, What::Start),
            Key::Clips => toggle(self, What::Clips),
            Key::Emoji => toggle(self, What::Emoji),
            Key::Activity => toggle(self, What::Activity),
            Key::Caps(on) => {
                if self.st.island() && !self.st.cfg.island.off.contains(&rancor_core::config::Live::Caps) {
                    self.flash(Flash::Caps(on), 1400);
                }
            }
            Key::Quit | Key::Away | Key::Sibling if self.run.hands_off => {}
            Key::Quit => {
                // All windows of it, as on a Mac.
                let id = self.st.owner.get(&wins::root_owner(wins::foreground())).cloned();
                if let Some(id) = id {
                    self.windows_of(&id).into_iter().for_each(wins::close);
                }
            }
            Key::Away => {
                let h = wins::root_owner(wins::foreground());
                if self.st.owner.contains_key(&h) {
                    wins::minimize(h);
                }
            }
            Key::Sibling => {
                // Its last one comes to the front, so that they all have their turn.
                let h = wins::root_owner(wins::foreground());
                let id = self.st.owner.get(&h).cloned();
                let next = self.st.wins.iter().filter(|w| !w.minimized && w.hwnd != h && self.st.owner.get(&w.hwnd) == id.as_ref()).next_back();
                if let Some(w) = next {
                    wins::activate(w.hwnd);
                }
            }
            Key::Quick => toggle(self, What::Quick(Quick::Main)),
            Key::Dock => self.dock_focus(),
            Key::Notes => {
                let to = if self.st.mac() { What::Centre } else { What::Home };
                if self.panel() == Some(&to) {
                    return self.close(true);
                }
                self.open(to.clone(), Some(self.here()), None);
                if to == What::Home && self.st.cfg.home.notifications {
                    self.st.tab = Tab::Notes;
                }
            }
            Key::Overview => self.toggle_mission(None),
            Key::Shot => self.toggle_snap(Default::default()),
            Key::Tray => {
                self.open(What::Quick(Quick::Main), Some(self.here()), None);
                // The icons only have places once Quick settings has been painted.
                self.focus_tray = true;
            }
            Key::App(n, new) => {
                if let Some(id) = self.st.tasks.get(n).map(|t| t.id.clone()) {
                    self.act(if new { Act::NewWindow(id) } else { Act::App(id) }, self.keyboard());
                }
            }
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.volume_shown();
            }
            Key::Switch(back) => {
                if self.st.switch.is_empty() {
                    self.windows();
                    self.switch_all = self.st.wins.iter().map(|w| w.hwnd).collect();
                    self.st.switch = self.switch_all.clone();
                    self.st.selected = 0;
                    self.st.drafts.remove(&Field::Filter);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.choose(if back { -1 } else { 1 });
            }
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchDone => {
                let to = self.st.switch.get(self.st.selected).copied();
                self.end_switch();
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
        }
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    pub fn end_switch(&mut self) {
        self.cancel(Tick::Switcher);
        keys::SWITCHING.store(false, Relaxed);
        self.st.switch.clear();
        self.switch_all.clear();
        if self.panel() == Some(&What::Switcher) {
            self.close(false);
        }
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE => return self.end_switch(),
            VK_LEFT => return self.choose(-1),
            VK_RIGHT => return self.choose(1),
            VK_UP | VK_DOWN => return self.go_switcher(if k == VK_UP { -1.0 } else { 1.0 }),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    wins::close(h);
                    self.st.switch.retain(|x| *x != h);
                    self.switch_all.retain(|x| *x != h);
                    self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                    self.dirty |= topic::VIEW;
                }
                return;
            }
            VK_RETURN => return self.key(keys::Key::SwitchDone),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let i = (k.0 - VK_1.0) as usize;
                if i < self.st.switch.len() {
                    self.st.selected = i;
                    self.key(keys::Key::SwitchDone);
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric() || *c == ' ') else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    /// One row up or down.
    fn go_switcher(&mut self, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let Some(here) = s.page.out.spots.get(self.st.selected).map(|s| s.r) else { return };
        let best = s.page.out.spots.iter().enumerate().filter(|(_, s)| (s.r.y - here.y) * dy > 1.0).min_by(|a, b| {
            let d = |r: &Rect| (r.y - here.y).abs() * 10.0 + (r.cx() - here.cx()).abs();
            d(&a.1.r).total_cmp(&d(&b.1.r))
        });
        if let Some((i, _)) = best {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    fn filter_switcher(&mut self) {
        let q = self.st.draft(Field::Filter).trim().to_string();
        let st = &self.st;
        let fits = |h: &isize| {
            let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) else { return false };
            let app = st.owner.get(h).map(|o| st.app_name(o)).unwrap_or_default();
            q.is_empty() || rancor_core::search::score(&q, &app).max(rancor_core::search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.switch_all.iter().filter(|h| fits(h)).copied().collect();
        self.st.switch = v;
        self.st.selected = 0;
        self.dirty |= topic::VIEW | topic::EDIT;
        if self.waiting(Tick::Switcher) {
            self.later(Tick::Switcher, 0);
        }
    }

    /// Put a panel that opened by itself under the user's control.
    fn keep_open(&mut self, h: isize) {
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            win::focus(h);
        }
    }

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        let Some(n) = self.index(h) else { return };
        match at {
            Some((x, y)) => {
                self.at_the_edge(n);
                let (x, y) = self.screens[n].point(x, y);
                self.over_dock(n, Some((x, y)));
                let on_pill = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Pill), _)));
                if self.st.island() {
                    let open = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Pill | Island::Second), _)));
                    let right = self.screens[n].island(Island::Pill).is_some_and(|r| x > r.cx());
                    let to = open && right && self.st.cfg.share.on && !crate::drop::held().is_empty();
                    if (self.st.offered, self.st.to_phone) != (open, to) {
                        (self.st.offered, self.st.to_phone) = (open, to);
                        self.dirty |= topic::VIEW;
                    }
                    if let (true, None, m, Some(r)) = (open, &self.shown.panel, self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Live, m, r);
                    }
                    if !open && self.soft && self.panel() == Some(&What::Live) {
                        return self.after(Tick::Unhover, 350);
                    }
                } else if on_pill && self.shown.panel.is_none() && self.st.cfg.home.stash {
                    (self.st.tab, self.st.day) = (Tab::Stash, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Home, m, r);
                    }
                }
                self.cancel(Tick::Unhover);
            }
            None => {
                self.over_dock(n, None);
                if std::mem::take(&mut self.st.offered) {
                    self.dirty |= topic::VIEW;
                }
                self.after(Tick::Unhover, 350)
            }
        }
    }
    /// What letting go of the files at this point of the dock would do.
    fn over_what(&self, n: usize, x: f32, y: f32) -> Option<(Over, Rect, String)> {
        let files = crate::drop::held();
        let st = &self.st;
        if files.is_empty() || !st.mac() || !matches!(self.screens[n].hit(st, x, y), Some((Slot::Bar(Island::Apps), _))) {
            return None;
        }
        let r = self.screens[n].island(Island::Apps)?;
        let d = layout::dock(st, self.screens[n].ctx);
        let at = d.along(x - r.x, y - r.y);
        let (t, a) = layout::cells(st, &d).into_iter().rfind(|c| c.1 <= at)?;
        let cell = d.cell(a, if matches!(t, Thing::Line(_)) { layout::DOCK_SEP } else { d.slot }).offset(r.x, r.y);
        let far = (at - a) / d.slot;
        // Programs are to be kept, everything else is to be opened.
        let programs = files.iter().all(|f| ["exe", "lnk"].contains(&rancor_core::listing::extension(f).as_str()));
        let kept = st.tasks.iter().filter(|t| t.pinned).count();
        let add = || tr("Add to Dock").to_string();
        Some(match t {
            Thing::Start => return None,
            Thing::Gap => (self.over.clone()?, cell, add()),
            Thing::App(i) if programs => (Over::NewApp((i + (far > 0.5) as usize).min(kept)), cell, add()),
            Thing::Line(Line::Apps) if programs => (Over::NewApp(kept), cell, add()),
            Thing::Line(Line::Apps) => return None,
            Thing::App(i) => (Over::App(st.tasks[i].id.clone()), cell, st.app_name(&st.tasks[i].id)),
            Thing::Stack(i) => {
                let k = &st.cfg.bar.stacks[i];
                let folder = matches!(st.shelves.get(&st.folder(&k.path)), Some(Some(_)));
                if folder && (0.22..0.78).contains(&far) {
                    (Over::Stack(k.path.clone()), cell, crate::views::stack::name(st, &k.path))
                } else {
                    (Over::NewStack(i + (far > 0.5) as usize), cell, add())
                }
            }
            Thing::Line(Line::Places) | Thing::Small(_) if !st.cfg.bar.places => return None,
            Thing::Line(Line::Places) => (Over::NewStack(0), cell, add()),
            Thing::Small(_) => (Over::NewStack(st.cfg.bar.stacks.len()), cell, add()),
            Thing::Bin => (Over::Bin, cell, tr("Recycle Bin").to_string()),
        })
    }
    /// Show what is going to take the files.
    fn over_dock(&mut self, n: usize, at: Option<(f32, f32)>) {
        let now = at.and_then(|(x, y)| self.over_what(n, x, y));
        let monitor = self.screens[n].m.id;
        if self.over == now.as_ref().map(|o| o.0.clone()) {
            // Its place may have moved, as the others make room.
            if let (Some((_, r, label)), Some(tip)) = (now, &mut self.shown.tip) {
                if tip.from != r {
                    *tip = Panel { what: What::Label(label), monitor, from: r };
                    self.dirty |= topic::VIEW;
                }
            }
            return;
        }
        let key = |o: &Over| match o {
            Over::App(id) => Some(id.clone()),
            Over::Stack(p) => Some(format!("stack:{p}")),
            Over::Bin => Some("bin:".into()),
            _ => None,
        };
        if let Some(k) = self.over.take().as_ref().and_then(key) {
            self.poke(&k, Poke::Up);
        }
        self.cancel(Tick::Spring);
        self.cancel(Tick::Gap);
        let open = self.st.gap.take().is_some();
        if open {
            self.dirty |= topic::APPS;
        }
        if let Some((o, r, label)) = now {
            if let Some(k) = key(&o) {
                self.poke(&k, Poke::Down);
            }
            if matches!(o, Over::App(_)) {
                self.later(Tick::Spring, 900);
            }
            // A gap that is there already moves along at once.
            if matches!(o, Over::NewApp(_) | Over::NewStack(_)) {
                self.later(Tick::Gap, if open { 0 } else { 160 });
            }
            self.shown.tip = Some(Panel { what: What::Label(label), monitor, from: r });
            self.over = Some(o);
        } else {
            self.shown.tip = None;
        }
        self.dirty |= topic::VIEW;
    }
    /// The papers in this folder look out of it, those of others go back.
    fn peek(&mut self, at: Option<String>) {
        if at.is_none() && self.st.peek.is_empty() {
            return;
        }
        if let Some(p) = at.as_ref().filter(|p| !self.st.peek.iter().any(|x| x.0 == **p)) {
            self.st.peek.push((p.clone(), rancor_motion::Animated::new(0.0)));
        }
        let (now, on) = (Instant::now(), self.motion.follow());
        for (p, v) in &mut self.st.peek {
            let to = if at.as_ref() == Some(p) { 1.0 } else { 0.0 };
            if v.target() != to {
                v.go(now, to, on);
            }
        }
        self.later(Tick::Peek, 0);
    }
    pub fn peeking(&mut self) {
        let now = Instant::now();
        self.dirty |= topic::APPS;
        if self.st.peek.iter().any(|p| !p.1.settled(now)) {
            self.after(Tick::Peek, 12);
        }
        self.st.peek.retain(|p| p.1.target() > 0.0 || !p.1.settled(now));
    }
    /// The others move apart where the files are going to be.
    pub fn make_room(&mut self) {
        self.st.gap = match self.over {
            Some(Over::NewApp(i)) => Some(Thing::App(i)),
            Some(Over::NewStack(i)) => Some(Thing::Stack(i)),
            _ => None,
        };
        self.dirty |= topic::APPS;
    }
    /// Whoever waits over an app with files wants to put them into one of its windows.
    pub fn spring(&mut self) {
        let Some(Over::App(id)) = &self.over else { return };
        if let Some(h) = self.st.tasks.iter().find(|t| t.id == *id).and_then(|t| t.windows.first().copied()) {
            wins::activate(h);
        }
    }
    fn drop_in(&mut self, over: Over, files: Vec<String>, copy: bool) {
        use rancor_platform::folder::Job;
        let work = |a: &App, job: Job| {
            if !a.run.hands_off {
                rancor_platform::folder::work(a.link_host(), job, |_| {});
            }
        };
        match over {
            Over::App(id) => {
                let target = self.st.app(&id).map_or(String::new(), |a| a.target.clone());
                self.expect();
                self.starts(&id);
                if !self.run.hands_off {
                    rancor_platform::dock::give(id, target, files);
                }
            }
            Over::Stack(p) => {
                let to = self.st.folder(&p);
                // On the same disk they move there, from another one they are copied, as everywhere.
                let near = files.iter().all(|f| f.get(..2).map(|d| d.to_lowercase()) == to.get(..2).map(|d| d.to_lowercase()));
                work(self, if copy || !near { Job::Copy(files, to) } else { Job::Move(files, to) });
            }
            Over::Bin => {
                work(self, Job::Bin(files));
                self.after(Tick::Minute, 1500);
            }
            Over::NewApp(at) => {
                let mut v: Vec<String> = self.st.pins().to_vec();
                let mut new = vec![];
                for f in files {
                    let exe = if f.to_lowercase().ends_with(".lnk") { rancor_platform::apps::link_target(&f).unwrap_or(f) } else { f };
                    let id = self.st.apps.iter().find(|a| a.target.eq_ignore_ascii_case(&exe)).map_or(exe, |a| a.id.clone());
                    v.retain(|p| *p != id);
                    new.push(id);
                }
                let at = at.min(v.len());
                self.st.order.retain(|o| !new.contains(o));
                let i = v
                    .get(at)
                    .and_then(|p| self.st.order.iter().position(|o| o == p))
                    .unwrap_or_else(|| at.checked_sub(1).and_then(|k| self.st.order.iter().position(|o| *o == v[k])).map_or(self.st.order.len(), |i| i + 1));
                self.st.order.splice(i..i, new.iter().cloned());
                v.splice(at..at, new);
                self.set(|c| c.bar.pins = Some(v));
            }
            Over::NewStack(at) => self.set(|c| {
                let new: Vec<Stack> = files.into_iter().filter(|f| !c.bar.stacks.iter().any(|s| s.path.eq_ignore_ascii_case(f))).map(|path| Stack { path, ..Default::default() }).collect();
                let at = at.min(c.bar.stacks.len());
                c.bar.stacks.splice(at..at, new);
            }),
        }
    }
    pub fn dropped(&mut self, h: isize, files: Vec<String>, text: Option<String>, copy: bool) {
        use rancor_core::stash::StashKind;
        let over = self.over.clone();
        if let Some(n) = self.index(h) {
            self.over_dock(n, None);
        }
        if let Some(o) = over.filter(|_| !files.is_empty()) {
            return self.drop_in(o, files, copy);
        }
        let to_phone = std::mem::take(&mut self.st.to_phone);
        let offered = std::mem::take(&mut self.st.offered);
        if offered && to_phone && !files.is_empty() {
            self.hand_over(&files);
            self.st.room = Room::Phone;
            self.dirty |= topic::VIEW;
        } else if offered && !files.is_empty() {
            // It stays there until it is taken away.
            self.keep(StashKind::Files(files));
            if let Some(i) = self.st.stash.items.iter_mut().max_by_key(|i| i.id) {
                i.pinned = true;
            }
            self.unsaved.stash = true;
            self.dirty |= topic::VIEW | topic::LISTS;
        } else if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        self.after(Tick::Unhover, 1200);
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        let Some(n) = self.index(h) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        match (what, &s.act) {
            (Ask::Focus, _) => self.focus_on(n, slot, place),
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                self.set_field(Some(*f));
                self.st.drafts.insert(*f, TextBox::new(&t));
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            _ => self.act(s.act, At { monitor: self.screens[n].m.id, slot, from: r, x: r.x, y: r.bottom() }),
        }
    }

    /// Beside the pointer, far enough for its shadow not to change the colour being picked.
    pub fn cursor_tip(&mut self, text: String) {
        let (x, y) = util::cursor();
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.tip = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_)).then_some(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(3)), (Place::Chrome(2), &Act::Tray(6))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }
}
