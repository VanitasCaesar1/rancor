//! Taking a picture of the screen. Everything stands still while something is chosen: a box, a
//! window, a whole screen, or writing that is to be read.
use crate::app::{App, Tick};
use crate::files::kit::style;
use crate::jobs::{self, Take};
use crate::ui::g;
use crate::views::topic;
use crate::win::{self, Button, Ev, Look};
use rancor_compose::{Actor, Align, Bitmap, Painter, Stage};
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::i18n::tr;
use rancor_core::snap::{self, Mode, Pull};
use rancor_core::stash::StashKind;
use rancor_core::{rect, Rect};
use rancor_platform::image::Pixels;
use rancor_platform::{self as os, wins};
use std::time::Instant;
use windows::core::Result;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const BAR_H: f32 = 46.0;
/// How far the row of buttons is from the lower edge, over most docks.
const LIFT: f32 = 104.0;
/// A box smaller than this was a click.
const LEAST: f32 = 5.0;
/// Seconds to get something ready first.
const WAITS: [u32; 2] = [5, 10];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Mode(Mode),
    Wait(u32),
    Shut,
}
pub struct Snap {
    mode: Mode,
    boards: Vec<Board>,
    /// The screen with the pointer.
    here: usize,
    pull: Option<Pull>,
    press: Option<Tool>,
    lit: Option<Tool>,
    /// Which of the windows there the pointer is on.
    at: Option<usize>,
    /// Who had the keyboard.
    before: isize,
}
struct Board {
    /// Its place on the desktop, in pixels.
    screen: Rect,
    id: isize,
    scale: f32,
    win: isize,
    stage: Stage,
    photo: Pixels,
    /// From the front to the back, in pixels of this screen.
    wins: Vec<(isize, Rect)>,
    _still: Actor,
    wash: Actor,
    dims: [Actor; 4],
    lines: [Actor; 4],
    size: Actor,
    bar: Actor,
    tools: Vec<(Tool, Rect)>,
}
/// The seconds are running.
pub struct Count {
    mode: Mode,
    left: u32,
    all: u32,
    win: isize,
    stage: Stage,
    face: Actor,
    scale: f32,
}
/// What is chosen on a screen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Choice {
    None,
    Box(Rect),
    Window(Rect, f32),
    All,
}

fn name(m: Mode) -> (char, &'static str) {
    match m {
        Mode::Area => ('\u{E7A8}', tr("Area")),
        Mode::Window => (g::NEW_WINDOW, tr("Window")),
        Mode::Screen => (g::SCREEN, tr("Screen")),
        Mode::Text => (g::TEXT, tr("Copy text")),
    }
}
fn plate(c: &Palette) -> Color {
    if c.dark {
        rgb(0x1c1c1f).alpha(0.94)
    } else {
        Color::WHITE.alpha(0.96)
    }
}

impl Board {
    fn new(a: &App, n: usize, photo: Pixels) -> Result<Board> {
        let o = &a.screens[n];
        let (m, k) = (&o.m, o.scale);
        let win = win::board(m.x, m.y, m.w, m.h)?;
        let made = (|| {
            let stage = Stage::new(&a.gfx, win)?;
            let all = (m.w as f32, m.h as f32);
            let now = Instant::now();
            let mut still = stage.actor(all)?;
            {
                let b = Bitmap::new(photo.w, photo.h, photo.bgra.clone());
                stage.paint(&mut still, all, 1.0, |p| p.image(&b, p.area(), 0.0, 1.0))?;
            }
            still.fade(now, 1.0, None)?;
            let flat = |c: Color| -> Result<Actor> {
                let mut x = stage.actor((0.0, 0.0))?;
                stage.tint(&mut x, c)?;
                Ok(x)
            };
            let wash = flat(a.st.pal.accent.alpha(0.34))?;
            let dark = Color::BLACK.alpha(0.36);
            let dims = [flat(dark)?, flat(dark)?, flat(dark)?, flat(dark)?];
            let lines = [flat(Color::WHITE)?, flat(Color::WHITE)?, flat(Color::WHITE)?, flat(Color::WHITE)?];
            let (size, bar) = (stage.actor((8.0, 8.0))?, stage.actor((8.0, 8.0))?);
            let place = |w: &wins::Win| Some((w.hwnd, wins::seen(w.hwnd)?.offset(-m.x as f32, -m.y as f32)));
            let wins = a.st.wins.iter().filter(|w| !w.minimized).filter_map(place).collect();
            Ok(Board { screen: rect(m.x as f32, m.y as f32, all.0, all.1), id: m.id, scale: k, win, stage, photo, wins, _still: still, wash, dims, lines, size, bar, tools: vec![] })
        })();
        made.inspect_err(|_| win::destroy(win))
    }
    fn all(&self) -> (f32, f32) {
        (self.screen.w, self.screen.h)
    }
    fn show(&mut self, a: &App, c: Choice, now: Instant) -> Result<()> {
        let (w, h) = self.all();
        let none = Rect::default();
        // What stays bright.
        let hole = match c {
            Choice::None => rect(0.0, h, 0.0, 0.0),
            Choice::Box(r) => r,
            Choice::Window(..) | Choice::All => rect(0.0, 0.0, w, h),
        };
        let around = [rect(0.0, 0.0, w, hole.y), rect(0.0, hole.bottom(), w, h - hole.bottom()), rect(0.0, hole.y, hole.x, hole.h), rect(hole.right(), hole.y, w - hole.right(), hole.h)];
        for (d, r) in self.dims.iter_mut().zip(around) {
            d.lie(now, r)?;
        }
        let t = self.scale.round().max(1.0);
        let edge = match c {
            Choice::Box(r) => Some((r.inset(-t, -t), t)),
            Choice::All => Some((rect(0.0, 0.0, w, h), 4.0 * t)),
            _ => None,
        };
        for (i, l) in self.lines.iter_mut().enumerate() {
            let r = edge.map_or(none, |(r, t)| match i {
                0 => rect(r.x, r.y, r.w, t),
                1 => rect(r.x, r.bottom() - t, r.w, t),
                2 => rect(r.x, r.y, t, r.h),
                _ => rect(r.right() - t, r.y, t, r.h),
            });
            l.lie(now, r)?;
            l.fade(now, edge.is_some() as u8 as f32, None)?;
        }
        let (r, q) = match c {
            Choice::Window(r, q) => (r, q),
            _ => (none, 0.0),
        };
        self.wash.lie(now, r)?;
        self.wash.corners(q)?;
        self.wash.fade(now, (r.w > 0.0) as u8 as f32, a.motion.follow())
    }
    /// How large the box is, beside the pointer.
    fn measure(&mut self, a: &App, r: Option<Rect>, at: (f32, f32), now: Instant) -> Result<()> {
        let Some(r) = r else { return self.size.fade(now, 0.0, None) };
        let (k, c, all) = (self.scale, &a.st.pal, self.all());
        let t = format!("{} × {}", r.w, r.h);
        let w = a.gfx.shared.measure(&t, 12.0, 600, None).0.ceil() + 18.0;
        self.stage.paint(&mut self.size, (w, 24.0), k, |p| {
            p.fill(p.area(), 8.0, plate(c));
            p.text(&t, p.area(), style(12.0, 600, c.text, Align::Center));
        })?;
        let (x, y) = snap::beside(at, (w * k, 24.0 * k), all, 14.0 * k);
        self.size.go(now, rect(x, y, (w * k).ceil(), (24.0 * k).ceil()), None)?;
        self.size.fade(now, 1.0, None)
    }
    /// Where the buttons are, in units, and how wide all of them.
    fn place(&mut self, wide: impl Fn(&str) -> f32) -> Rect {
        let mut x = 6.0;
        self.tools.clear();
        let mut add = |t: Tool, w: f32| {
            self.tools.push((t, rect(x, 6.0, w, BAR_H - 12.0)));
            x += w + 2.0;
        };
        for m in Mode::ALL {
            add(Tool::Mode(m), wide(name(m).1) + 46.0);
        }
        for n in WAITS {
            add(Tool::Wait(n), wide(&later(n)) + 46.0);
        }
        add(Tool::Shut, BAR_H - 12.0);
        let w = x + 4.0;
        rect(((self.screen.w / self.scale - w) / 2.0).round(), (self.screen.h / self.scale - LIFT - BAR_H).round(), w, BAR_H)
    }
    fn letter(&mut self, a: &App, s: &Snap, now: Instant) -> Result<()> {
        let (k, c) = (self.scale, &a.st.pal);
        let at = self.place(|t| a.gfx.shared.measure(t, 13.0, 550, None).0.ceil());
        let tools = &self.tools;
        self.stage.paint(&mut self.bar, (at.w, at.h), k, |p| {
            p.fill(p.area(), BAR_H / 2.0, plate(c));
            p.stroke_gradient(p.area().inset(0.5, 0.5), BAR_H / 2.0, 1.0, &[(0.0, c.text.alpha(0.22)), (1.0, c.text.alpha(0.08))], false);
            for (t, r) in tools {
                let on = *t == Tool::Mode(s.mode);
                let q = r.h / 2.0;
                if on {
                    p.fill(*r, q, c.accent);
                } else if s.lit == Some(*t) {
                    p.fill(*r, q, c.text.alpha(if s.press == Some(*t) { 0.16 } else { 0.09 }));
                }
                let ink = if on { Color::WHITE } else { c.text };
                let (icon, label) = match t {
                    Tool::Mode(m) => (name(*m).0, name(*m).1.to_string()),
                    Tool::Wait(n) => (g::TIMER, later(*n)),
                    Tool::Shut => {
                        p.icon(g::CLOSE, *r, 11.0, c.dim);
                        continue;
                    }
                };
                p.icon(icon, rect(r.x + 10.0, r.y, 20.0, r.h), 14.0, ink);
                p.text(&label, rect(r.x + 34.0, r.y, r.w - 36.0, r.h), style(13.0, 550, ink, Align::Left));
            }
        })?;
        self.bar.go(now, at.scale(k), None)
    }
    fn tool(&self, x: f32, y: f32) -> Option<Tool> {
        let at = self.bar.at().scale(1.0 / self.scale);
        let (x, y) = (x / self.scale - at.x, y / self.scale - at.y);
        self.tools.iter().find(|t| t.1.contains(x, y)).map(|t| t.0)
    }
    /// The pointer is on the row of buttons.
    fn on_bar(&self, x: f32, y: f32) -> bool {
        self.bar.at().contains(x, y)
    }
}
fn later(wait: u32) -> String {
    format!("{} {wait} s", tr("In"))
}
fn count_face(p: &mut Painter, c: &Palette, left: u32, all: u32) {
    let (w, h) = p.size;
    p.circle(w / 2.0, h / 2.0, w / 2.0, plate(c));
    p.ring(w / 2.0, h / 2.0, w / 2.0 - 7.0, 4.0, left as f32 / all.max(1) as f32, c.accent, c.track);
    p.text(&left.to_string(), p.area(), style(30.0, 600, c.text, Align::Center));
}

impl App {
    /// The keys for it, or a button: begin, or stop what was begun.
    pub fn toggle_snap(&mut self, mode: Mode) {
        if self.snap.is_some() || self.count.is_some() {
            self.drop_count();
            return self.end_snap();
        }
        self.start_snap(mode);
    }
    fn start_snap(&mut self, mode: Mode) {
        if self.run.hands_off || self.screens.is_empty() {
            return;
        }
        // First the picture, so that whatever is open is in it.
        let photos: Vec<Option<Pixels>> = self.screens.iter().map(|s| os::snap::screen(rect(s.m.x as f32, s.m.y as f32, s.m.w as f32, s.m.h as f32))).collect();
        self.windows();
        let mut boards = vec![];
        for (n, p) in photos.into_iter().enumerate() {
            match p.ok_or(windows::Win32::Foundation::E_FAIL.into()).and_then(|p| Board::new(self, n, p)) {
                Ok(b) => boards.push(b),
                Err(e) => {
                    eprintln!("{e}");
                    boards.into_iter().for_each(gone);
                    // The one of Windows can still do it.
                    os::util::open("ms-screenclip:");
                    return;
                }
            }
        }
        let before = wins::foreground();
        let here = self.here();
        let here = boards.iter().position(|b| b.id == here).unwrap_or(0);
        for b in &boards {
            b.stage.commit();
            win::visible(b.win, true);
            win::raise(b.win);
        }
        self.drop_mission();
        self.close(false);
        self.hide_tip();
        win::focus(boards[here].win);
        self.snap = Some(Snap { mode, boards, here, pull: None, press: None, lit: None, at: None, before });
        let (x, y) = self.pointer();
        self.snap_shows(true);
        self.snap_moved(here, x, y, true);
        crate::uia::announce(self, &format!("{}: {}", tr("Screenshot"), name(mode).1));
    }
    /// Leave everything as it was.
    pub fn end_snap(&mut self) {
        let Some(s) = self.snap.take() else { return };
        win::capture(None);
        win::pointer(Look::Arrow);
        s.boards.into_iter().for_each(gone);
        if wins::exists(s.before) {
            wins::front(s.before);
        }
        self.after(Tick::Trim, 3000);
        self.dirty |= topic::VIEW;
    }
    fn with_snap(&mut self, f: impl FnOnce(&mut App, &mut Snap)) {
        if let Some(mut s) = self.snap.take() {
            f(self, &mut s);
            s.boards.iter().for_each(|b| b.stage.commit());
            self.snap = Some(s);
        }
    }
    /// Show what is chosen on every screen, and the buttons on the one with the pointer.
    fn snap_shows(&mut self, letters: bool) {
        self.with_snap(|a, s| {
            let now = Instant::now();
            for n in 0..s.boards.len() {
                let mine = n == s.here;
                let b = &s.boards[n];
                let c = match (s.mode, s.pull.filter(|_| mine)) {
                    (Mode::Area | Mode::Text, Some(p)) => Choice::Box(p.rect(b.all())),
                    (Mode::Window, _) => match s.at.filter(|_| mine) {
                        Some(i) => Choice::Window(b.wins[i].1, os::snap::corners(b.wins[i].0)),
                        None => Choice::Window(Rect::default(), 0.0),
                    },
                    (Mode::Screen, _) if mine => Choice::All,
                    _ => Choice::None,
                };
                let quiet = s.pull.is_some();
                let mut b = s.boards.remove(n);
                let _ = b.show(a, c, now);
                if letters && mine {
                    let _ = b.letter(a, s, now);
                }
                for d in &mut b.dims {
                    let _ = d.fade(now, 1.0, a.motion.follow());
                }
                let _ = b.bar.fade(now, (mine && !quiet) as u8 as f32, a.motion.follow());
                s.boards.insert(n, b);
            }
        });
    }
    fn snap_moved(&mut self, n: usize, x: i32, y: i32, always: bool) {
        let mut letters = always;
        let mut show = always;
        self.with_snap(|a, s| {
            let (x, y) = (x as f32, y as f32);
            let now = Instant::now();
            if let Some(p) = &mut s.pull {
                let b = &mut s.boards[s.here];
                p.go((x, y), win::held(VK_SPACE), win::held(VK_SHIFT), b.all());
                let r = p.rect(b.all());
                let _ = b.measure(a, Some(r), (x, y), now);
                show = true;
                return;
            }
            letters |= s.here != n;
            s.here = n;
            let b = &s.boards[n];
            let lit = b.tool(x, y);
            letters |= lit != s.lit;
            s.lit = lit;
            let on_bar = b.on_bar(x, y);
            let at = if s.mode == Mode::Window && !on_bar { snap::under(&b.wins, x, y) } else { None };
            show |= letters || at != s.at;
            s.at = at;
            win::pointer(if s.mode.pulls() && !on_bar { Look::Cross } else { Look::Arrow });
        });
        if show {
            self.snap_shows(letters);
        }
    }
    fn snap_mode(&mut self, m: Mode) {
        if let Some(s) = &mut self.snap {
            (s.mode, s.at) = (m, None);
            let n = s.here;
            let (x, y) = self.pointer();
            let o = self.snap.as_ref().map_or(Rect::default(), |s| s.boards[n].screen);
            self.snap_moved(n, x - o.x as i32, y - o.y as i32, true);
        }
    }
    fn snap_tool(&mut self, t: Tool) {
        match t {
            Tool::Mode(m) => self.snap_mode(m),
            Tool::Wait(all) => {
                // Everything can be used again until the time is up.
                let Some((mode, here)) = self.snap.as_ref().map(|s| (s.mode, s.here)) else { return };
                self.end_snap();
                self.start_count(mode, here, all);
            }
            Tool::Shut => self.end_snap(),
        }
    }
    fn snap_release(&mut self, x: i32, y: i32) {
        win::capture(None);
        let Some(s) = &mut self.snap else { return };
        if let Some(t) = s.press.take() {
            let b = &s.boards[s.here];
            if b.tool(x as f32, y as f32) == Some(t) {
                self.snap_tool(t);
            }
            return;
        }
        let n = s.here;
        if let Some(p) = s.pull.take() {
            let r = p.rect(s.boards[n].all());
            if r.w < LEAST && r.h < LEAST {
                self.with_snap(|_, s| drop(s.boards[n].size.fade(Instant::now(), 0.0, None)));
                return self.snap_shows(false);
            }
            return self.snap_take(Choice::Box(r));
        }
        match s.mode {
            Mode::Window if s.at.is_some() => self.snap_take(Choice::Window(Rect::default(), 0.0)),
            Mode::Screen => self.snap_take(Choice::All),
            _ => {}
        }
    }
    /// This is it.
    fn snap_take(&mut self, c: Choice) {
        let Some(s) = &self.snap else { return };
        let b = &s.boards[s.here];
        let take = match c {
            Choice::None => return,
            Choice::Box(r) => {
                self.snap_last = Some((b.id, r));
                Take::Seen(b.photo.cut(r), 0.0)
            }
            Choice::All => Take::Seen(b.photo.cut(rect(0.0, 0.0, b.screen.w, b.screen.h)), 0.0),
            Choice::Window(..) => {
                let Some(i) = s.at else { return };
                let (h, r) = b.wins[i];
                let (seen, q) = (b.photo.cut(r), os::snap::corners(h));
                // What nothing lies on is taken as it is seen, glass and all.
                if snap::free(&b.wins, i, b.all()) {
                    Take::Seen(seen, q)
                } else {
                    Take::Window(h, seen, q)
                }
            }
        };
        let text = s.mode == Mode::Text;
        self.end_snap();
        jobs::snap(&self.link, take, text, self.st.cfg.general.shots_folder);
    }
    fn snap_key(&mut self, k: VIRTUAL_KEY) {
        let Some(s) = &mut self.snap else { return };
        let (n, mode, pulling) = (s.here, s.mode, s.pull.is_some());
        match k {
            VK_ESCAPE if pulling => {
                s.pull = None;
                win::capture(None);
                self.with_snap(|_, s| drop(s.boards[n].size.fade(Instant::now(), 0.0, None)));
                self.snap_shows(false);
            }
            VK_ESCAPE => self.end_snap(),
            _ if pulling => {}
            VK_TAB => self.snap_mode(mode.next(win::held(VK_SHIFT))),
            VK_SPACE => self.snap_mode(if mode == Mode::Window { Mode::Area } else { Mode::Window }),
            // The same box as last time.
            VK_RETURN if mode.pulls() => {
                let b = &s.boards[n];
                let all = b.all();
                if let Some((_, r)) = self.snap_last.filter(|l| l.0 == b.id && l.1.right() <= all.0 && l.1.bottom() <= all.1) {
                    self.snap_take(Choice::Box(r));
                }
            }
            VK_RETURN if mode == Mode::Screen => self.snap_take(Choice::All),
            VK_RETURN if s.at.is_some() => self.snap_take(Choice::Window(Rect::default(), 0.0)),
            _ => {}
        }
    }
    /// Something happened on one of its windows, or a key was pressed while it is open. Answers whether it was for us.
    pub fn snap_event(&mut self, e: &Ev) -> bool {
        if let Some(c) = &self.count {
            match *e {
                Ev::Release(h, ..) if h == c.win => self.drop_count(),
                Ev::Display => self.drop_count(),
                _ => {}
            }
        }
        let Some(s) = &self.snap else { return false };
        let ours = |h: isize| s.boards.iter().position(|b| b.win == h);
        match *e {
            Ev::Move(h, x, y) => ours(h).map(|n| self.snap_moved(n, x, y, false)).is_some(),
            Ev::Press(h, b, x, y) => match ours(h) {
                Some(n) => {
                    self.snap_press(n, b, x, y);
                    true
                }
                None => false,
            },
            Ev::Release(h, b, x, y) => match ours(h) {
                Some(_) => {
                    if b == Button::Left {
                        self.snap_release(x, y);
                    }
                    true
                }
                None => false,
            },
            Ev::Leave(h) | Ev::Wheel(h, ..) => ours(h).is_some(),
            Ev::Active(h, on) => {
                let mine = ours(h).is_some();
                let to = wins::foreground();
                if mine && !on && !s.boards.iter().any(|b| b.win == to) {
                    // Somebody else wants to be seen, and keeps the keyboard.
                    if let Some(s) = &mut self.snap {
                        s.before = 0;
                    }
                    self.end_snap();
                }
                mine
            }
            Ev::Key(k) => {
                self.snap_key(VIRTUAL_KEY(k));
                true
            }
            Ev::Char(_) => true,
            Ev::Display => {
                self.end_snap();
                false
            }
            _ => false,
        }
    }
    fn snap_press(&mut self, n: usize, button: Button, x: i32, y: i32) {
        self.snap_moved(n, x, y, false);
        let Some(s) = &mut self.snap else { return };
        if button != Button::Left {
            return self.snap_key(VK_ESCAPE);
        }
        win::capture(Some(s.boards[n].win));
        if s.lit.is_some() || s.boards[n].on_bar(x as f32, y as f32) {
            s.press = s.lit;
            return self.snap_shows(true);
        }
        if s.mode.pulls() {
            s.pull = Some(Pull::new((x as f32, y as f32)));
            self.snap_shows(false);
        }
    }

    // First some seconds to open a menu, or whatever goes away when something else is clicked.

    fn start_count(&mut self, mode: Mode, n: usize, all: u32) {
        let Some(s) = self.screens.get(n) else { return };
        let (k, side) = (s.scale, (84.0 * s.scale).ceil());
        let (x, y) = (s.m.x + (s.m.w - side as i32) / 2, s.m.y + s.m.h - ((LIFT + 84.0) * k) as i32);
        let Ok(win) = win::board(x, y, side as i32, side as i32) else { return };
        let made = Stage::new(&self.gfx, win).and_then(|stage| {
            let mut face = stage.actor((side, side))?;
            face.fade(Instant::now(), 1.0, None)?;
            Ok(Count { mode, left: all, all, win, stage, face, scale: k })
        });
        match made {
            Ok(c) => {
                self.count = Some(c);
                self.paint_count();
                win::visible(win, true);
                win::raise(win);
                self.later(Tick::Snap, 1000);
            }
            Err(_) => win::destroy(win),
        }
    }
    fn paint_count(&mut self) {
        let c = &self.st.pal;
        if let Some(n) = &mut self.count {
            let _ = n.stage.paint(&mut n.face, (84.0, 84.0), n.scale, |p| count_face(p, c, n.left, n.all));
            n.stage.commit();
        }
    }
    fn drop_count(&mut self) {
        self.cancel(Tick::Snap);
        if let Some(c) = self.count.take() {
            win::visible(c.win, false);
            let w = c.win;
            drop(c);
            win::destroy(w);
        }
    }
    /// A second has gone by, or what was open is closed now.
    pub fn snap_tick(&mut self) {
        let next = std::mem::take(&mut self.snap_mode_next);
        let Some(c) = &mut self.count else { return self.toggle_snap(next) };
        c.left -= 1;
        if c.left > 0 {
            self.paint_count();
            return self.later(Tick::Snap, 1000);
        }
        let mode = c.mode;
        self.drop_count();
        // Once more without the numbers.
        win::next_frame();
        self.start_snap(mode);
    }

    /// It is saved and copied.
    pub fn snapped(&mut self, c: jobs::Copied) {
        let path = match &c.kind {
            StashKind::Image(p) => p.clone(),
            _ => return,
        };
        if self.st.cfg.feeds.clipboard {
            self.keep_as(c.kind, c.picture);
            if let (Some(id), Some(p)) = (self.st.stash.items.first().map(|i| i.id), c.small) {
                return self.offer(id, p);
            }
        }
        self.say(tr("Screenshot"), &os::util::file_stem(&path));
    }
    /// The writing in a picture.
    pub fn read_out(&mut self, t: String) {
        if t.trim().is_empty() {
            return self.say(tr("No text found there"), "");
        }
        os::clipboard::write(self.host, &os::clipboard::Clip::Text(t.clone()));
        if self.st.cfg.feeds.clipboard {
            self.keep(StashKind::Text(t.clone()));
        }
        self.say(tr("Copied"), &t.replace('\n', " "));
    }
}
fn gone(b: Board) {
    let w = b.win;
    win::visible(w, false);
    drop(b);
    win::destroy(w);
}
