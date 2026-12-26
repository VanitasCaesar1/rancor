//! One screen: its two windows, the islands and whatever is open above them.
use crate::clips::Flight;
use crate::layout;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use rancor_compose::parts::{Frame, Lens};
use rancor_compose::play::{Away, Carrier, Held};
use rancor_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer, Shot, Thumbs};
use rancor_core::color::Color;
use rancor_core::config::{Edge, Island, Piece, Spread};
use rancor_core::{rect, Rect};
use rancor_motion::{Animated, Motion};
use rancor_platform::arrange::Aim;
use rancor_platform::taskbar::Strip;
use rancor_platform::util::Monitor;
use rancor_platform::wins::Landing;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: isize,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

/// Which island a panel grows out of, if it does. From a menu bar everything hangs down instead.
pub fn grows_from(st: &State, w: &What) -> Option<Island> {
    match w {
        What::Live => Some(Island::Pill),
        What::Code | What::Shot if st.island() => Some(Island::Pill),
        _ if st.mac() => None,
        What::Home | What::Start | What::Code | What::Clips | What::Emoji | What::Shot | What::Update => Some(Island::Pill),
        What::Quick(_) => Some(Island::Status),
        _ => None,
    }
}
pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Settings(_) | What::Welcome(_) | What::Switcher | What::Activity | What::Messages)
}

/// How much of the bar a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// The menu bar stays, the dock is gone.
    Menu,
    /// Only the pill, because it has something to say.
    Pill,
    /// Nothing of it, but there is a panel in the middle of the screen.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Pill,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    pub fn shows(self, i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Menu => i != Island::Apps,
            Side::Pill => i == Island::Pill,
            Side::Panel | Side::Gone => false,
        }
    }
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    /// What came out of a line of the menu.
    pub sub: Option<Panel>,
    pub tip: Option<Panel>,
    /// An island under the pointer while it is being dragged, and the pointer's place.
    pub held: Option<(Island, f32)>,
    pub cargo: Option<Cargo>,
    /// A widget of the desktop on the pointer, and its corner.
    pub piece: Option<(Piece, (f32, f32))>,
    /// A window the user pulls to an edge.
    pub aim: Option<Aim>,
    /// Something was just chosen from the menu.
    pub chosen: bool,
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Sub,
    Menu,
    Sheet,
    Pop,
    Bar(Island),
    /// On the desktop, under all windows.
    Low(Piece),
}

/// The widgets of the desktop: two windows of their own below all others, as above, and what is in them.
pub struct Low {
    show: isize,
    pub input: isize,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    pub all: Vec<(Piece, Surface)>,
    region: Vec<(i32, i32, i32, i32, i32)>,
}
impl Low {
    fn new(gfx: &Gfx, m: &Monitor) -> Result<Low> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h, false)?;
        let made = (|| {
            let c = &gfx.compositor;
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(rancor_platform::util::hwnd(show), false)? };
            let root = c.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            Ok((target, root))
        })();
        match made {
            Ok((_target, root)) => {
                let l = Low { show, input, _target, root, all: vec![], region: vec![] };
                l.lie_down();
                win::visible(show, true);
                win::visible(input, true);
                l.lie_down();
                Ok(l)
            }
            Err(e) => {
                win::destroy(input);
                win::destroy(show);
                Err(e)
            }
        }
    }
    pub fn lie_down(&self) {
        rancor_platform::desk::float(self.show, self.input);
    }
    /// Is enough of the desktop to be seen?
    pub fn seen(&self) -> bool {
        rancor_platform::desk::seen(self.show)
    }
}
impl Drop for Low {
    fn drop(&mut self) {
        crate::uia::forget(self.input);
        let _ = self._target.Close();
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

/// A minimised window in the dock. The window manager draws it on top of ours, so it is told where, again and again.
struct Mini {
    win: isize,
    /// Its place on the page of the dock.
    at: [Animated; 4],
    icon: Option<Rc<Bitmap>>,
    /// It flies there first.
    seen: Instant,
}
/// How long Windows takes to fly a window into the dock.
const FLIGHT: Duration = Duration::from_millis(260);

/// The two windows of a screen, and what they keep free along its edges.
pub struct Ground {
    show: isize,
    input: isize,
    strips: [Option<Strip>; 2],
}
impl Ground {
    pub fn give_up(mut self) {
        self.strips = [None, None];
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

pub struct Overlay {
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// The islands, and what opens above them.
    bars: ContainerVisual,
    panels: ContainerVisual,
    style: GlassStyle,
    wall: Option<Layer>,
    lens: Lens,
    thumbs: Thumbs,
    thumbs_at: Option<Instant>,
    /// The pictures in panels.
    pics: Vec<Shot>,
    minis: Vec<Mini>,
    /// Where the pointer is along the dock, while the icons grow under it.
    lens_x: Option<f32>,
    /// What the name of an icon belongs to: it stays above the icon.
    tip_from: Option<(Rect, (f32, f32))>,
    /// Along the top and along the bottom.
    strips: [Option<Strip>; 2],
    pub bar: Vec<(Island, Surface)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier)>,
    pop: Option<Surface>,
    sheet: Option<Surface>,
    menu: Option<Surface>,
    sub: Option<Surface>,
    tip: Option<Surface>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Surface>,
    target: Option<[Frame; 2]>,
    leaving: Vec<(Surface, Option<Carrier>)>,
    /// Pictures on their way to the pill or into a program, and when they are there.
    flights: Vec<(ContainerVisual, Instant)>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    pub side: Side,
    /// The pill is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    hide_at: Option<Instant>,
    pub low: Option<Low>,
    /// The pointer is on the desktop, not on what lies above the windows.
    pub lower: bool,
}

impl Overlay {
    /// `seat`: what the one before has left on this screen.
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor, seat: Option<Ground>) -> Result<Overlay> {
        let s = match seat {
            Some(s) => s,
            None => {
                let (show, input) = win::pair(m.x, m.y, m.w, m.h, true)?;
                Ground { show, input, strips: [None, None] }
            }
        };
        match Self::inside(gfx, st, m, s.show, s.input) {
            Ok(mut o) => {
                o.strips = s.strips;
                Ok(o)
            }
            Err(e) => {
                s.give_up();
                Err(e)
            }
        }
    }
    /// Make room for another one that looks different. The windows and what they keep free at the edges stay: taking that back
    /// would move every maximised window on the screen, there and back again, and take the better part of a second.
    pub fn vacate(mut self) -> Ground {
        self.clear_out();
        let _ = self._target.Close();
        win::region(self.input, &[]);
        Ground { show: std::mem::take(&mut self.show), input: std::mem::take(&mut self.input), strips: std::mem::take(&mut self.strips) }
    }
    fn clear_out(&mut self) {
        self.thumbs.clear();
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let scale = m.scale * st.cfg.general.size.factor();
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(rancor_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        root.Children()?.InsertAtTop(&bars)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            ctx: Ctx { apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            show,
            input,
            gfx: gfx.clone(),
            _target: target,
            bars,
            panels,
            style: GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
            wall: None,
            lens: Lens::new(gfx)?,
            thumbs: Thumbs::new(show),
            thumbs_at: None,
            pics: vec![],
            minis: vec![],
            lens_x: None,
            tip_from: None,
            strips: [None, None],
            bar: vec![],
            carriers: vec![],
            pop: None,
            sheet: None,
            menu: None,
            sub: None,
            tip: None,
            cargo: None,
            target: None,
            leaving: vec![],
            flights: vec![],
            held: None,
            region: vec![],
            side: Side::Here,
            alone: false,
            unseen: false,
            kept_off: false,
            hide_at: None,
            low: None,
            lower: false,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(o)
    }
    fn shadow(st: &State) -> f32 {
        if st.pal.dark {
            0.62
        } else {
            0.4
        }
    }
    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    /// Glass made of a blurred picture of the wallpaper; `None` for live blur or a plain colour.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>) -> Result<()> {
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            Some(b) => {
                let l = self.gfx.layer()?;
                let t = st.pal.tone;
                l.paint(b.w as f32, b.h as f32, 1.0, |p| {
                    // Into the range on which text can be read, once and for all.
                    p.fill(p.area(), 0.0, if t.low > 0.0 { Color::WHITE } else { Color::BLACK });
                    p.image(b, p.area(), 0.0, t.high - t.low)
                })?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None => Backdrop::Live,
        };
        self.style = GlassStyle::new(&self.gfx, backdrop, self.scale, Self::shadow(st))?;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.sub, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            s.redo(&cx, &self.style)?;
        }
        for (_, s) in self.low.iter_mut().flat_map(|l| &mut l.all) {
            s.redo(&cx, &self.style)?;
        }
        self.target = None;
        Ok(())
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, st: &State, on: bool) {
        let all = if on { layout::strips(st, self.ctx) } else { [(Edge::Top, 0.0), (Edge::Bottom, 0.0)] };
        // A window can hold only one of them.
        for (i, h) in [self.show, self.input].into_iter().enumerate() {
            let height = (all[i].1 * self.scale).round() as i32;
            if height == 0 {
                if let Some(s) = self.strips[i].take() {
                    s.leave();
                }
            } else {
                self.strips[i].get_or_insert_with(|| Strip::new(h, win::STRIP)).set(&self.m, all[i].0, height);
            }
        }
    }
    /// The edge from behind which the bar comes back.
    fn hiding(st: &State) -> Edge {
        st.edge(Island::Apps)
    }
    /// The part of the monitor the bar needs, down to the edge: `left, top, right, bottom`.
    pub fn area(&self, st: &State) -> (i32, i32, i32, i32) {
        if st.mac() {
            // Only the dock itself: next to it there is room for windows.
            return self.pixels(layout::dock_rect(st, self.ctx));
        }
        let high = layout::STRIP + 4.0 - layout::MARGIN;
        let (m, h) = (&self.m, (high * self.scale).round() as i32);
        match Self::hiding(st) {
            Edge::Bottom => (m.x, m.y + m.h - h, m.x + m.w, m.y + m.h),
            Edge::Top => (m.x, m.y, m.x + m.w, m.y + h),
            Edge::Left => (m.x, m.y, m.x + h, m.y + m.h),
            Edge::Right => (m.x + m.w - h, m.y, m.x + m.w, m.y + m.h),
        }
    }
    fn pixels(&self, r: Rect) -> (i32, i32, i32, i32) {
        let k = |v: f32| (v * self.scale).round() as i32;
        (self.m.x + k(r.x), self.m.y + k(r.y), self.m.x + k(r.right()), self.m.y + k(r.bottom()))
    }
    /// Is a point of the desktop over the bar, or as good as? What is next to it belongs to the window there,
    /// however close to the edge of the screen.
    pub fn over(&self, st: &State, (x, y): (i32, i32)) -> bool {
        let r = if st.mac() {
            layout::dock_rect(st, self.ctx)
        } else {
            let all = self.bar.iter().map(|b| b.1.rect).filter(|r| r.w > 0.0);
            all.reduce(|a, b| {
                let (l, t) = (a.x.min(b.x), a.y.min(b.y));
                rect(l, t, a.right().max(b.right()) - l, a.bottom().max(b.bottom()) - t)
            })
            .unwrap_or_default()
        };
        // Up to the edge, a little to the sides, and some more towards the screen, where names come up.
        let (side, far, edge) = (14.0, 18.0, 24.0);
        let (l, t, r, b) = self.pixels(match Self::hiding(st) {
            Edge::Bottom => rect(r.x - side, r.y - far, r.w + 2.0 * side, r.h + far + edge),
            Edge::Top => rect(r.x - side, r.y - edge, r.w + 2.0 * side, r.h + far + edge),
            Edge::Left => rect(r.x - edge, r.y - side, r.w + far + edge, r.h + 2.0 * side),
            Edge::Right => rect(r.x - far, r.y - side, r.w + far + edge, r.h + 2.0 * side),
        });
        (l..r).contains(&x) && (t..b).contains(&y)
    }
    /// The edge a panel belongs to: it opens away from there.
    fn edge_of(&self, st: &State, p: &Panel) -> Edge {
        if !st.mac() {
            st.cfg.bar.edge
        } else if layout::on_dock(st, self.ctx, p.from.cx(), p.from.cy()) {
            st.cfg.bar.side
        } else {
            Edge::Top
        }
    }
    pub fn forget_strip(&mut self) {
        self.strips = [None, None];
    }

    /// Bring the widgets of the desktop in line with the state.
    fn lay_out(&mut self, st: &State, motion: Motion, held: Option<(Piece, (f32, f32))>, dirty: u32) -> Result<()> {
        if st.monitor != self.m.id || st.cfg.desktop.widgets.is_empty() {
            self.low = None;
            return Ok(());
        }
        let want = layout::widgets(st, self.ctx, held);
        if self.low.is_none() {
            self.low = Some(Low::new(&self.gfx, &self.m)?);
        }
        let Some(low) = &mut self.low else { return Ok(()) };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let mut old = std::mem::take(&mut low.all);
        for (p, r) in &want {
            let what = What::Piece(*p);
            let s = match old.iter().position(|o| o.0 == *p) {
                Some(i) => {
                    let mut s = old.remove(i).1;
                    let on = held.is_some_and(|h| h.0 == *p);
                    s.update(&cx, &what, *r, dirty, if on { None } else { motion.panel() })?;
                    s
                }
                None => {
                    let s = Surface::new(&cx, &self.style, (self.m.w as f32, self.m.h as f32), &what, *r, (0.5, 0.5))?;
                    low.root.Children()?.InsertAtTop(&s.glass.root)?;
                    s.glass.pop_in(px(*r, self.scale).center_point(), 0.92, motion.popover())?;
                    s
                }
            };
            low.all.push((*p, s));
        }
        for (_, s) in old {
            s.glass.pop_out(motion.popover())?;
            self.leaving.push((s, None));
        }
        let k = self.scale;
        let v: Vec<_> = low.all.iter().map(|(_, s)| px(s.rect, k)).map(|r| (r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (18.0 * k) as i32)).collect();
        if v != low.region {
            win::region(low.input, &v);
            low.region = v;
        }
        Ok(())
    }
    /// The one in the hand lies above the others, and is a little larger.
    pub fn hold_piece(&self, p: Piece, on: bool, motion: Motion) {
        let Some(l) = &self.low else { return };
        if let Some((_, s)) = l.all.iter().find(|a| a.0 == p) {
            if on {
                let _ = l.root.Children().and_then(|c| c.Remove(&s.glass.root).and_then(|_| c.InsertAtTop(&s.glass.root)));
            }
            let _ = s.glass.lift(if on && !motion.reduced { (-4.0 * self.scale).round() } else { 0.0 }, motion.feedback());
        }
    }
    /// Bring everything on this screen in line with the state.
    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let (panel, menu, sub, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.sub), mine(&shown.tip));
        let grown = panel.as_ref().and_then(|p| Some((grows_from(st, &p.what)?, views::size(st, &sh, self.ctx, &p.what))));
        let mut places = layout::islands(st, &sh, &mut self.ctx, grown);
        if self.alone {
            if let Some(p) = places.iter_mut().find(|p| p.0 == Island::Pill) {
                p.1.x = ((self.ctx.w - p.1.w) / 2.0).round();
            }
        }
        if let Some((i, x)) = shown.held {
            if let Some(p) = places.iter_mut().find(|p| p.0 == i) {
                p.1.x = x - p.1.w / 2.0;
            }
        }
        let anchor_at = |e: Edge| match e {
            Edge::Bottom => (0.5, 1.0),
            Edge::Top => (0.5, 0.0),
            Edge::Left => (0.0, 0.5),
            Edge::Right => (1.0, 0.5),
        };
        // In the other style what hangs from the menu bar grows down, and what stands on the dock grows away from it.
        let edge_of = |p: &Option<Panel>| p.as_ref().map_or(Edge::Top, |p| self.edge_of(st, p));
        let (pop_edge, tip_edge) = (edge_of(&panel), edge_of(&tip));
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let first = self.bar.is_empty();
        let unseen = std::mem::take(&mut self.unseen);

        let mut old = std::mem::take(&mut self.bar);
        for (i, r) in &places {
            let what = panel.as_ref().map(|p| &p.what).filter(|w| grows_from(st, w) == Some(*i)).cloned().unwrap_or(What::Island(*i));
            match old.iter().position(|b| b.0 == *i) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    let held = shown.held.is_some_and(|h| h.0 == *i);
                    let opens = matches!(s.what, What::Island(_)) && !matches!(what, What::Island(_));
                    // Growing swings a little, going back does not.
                    let alive = st.island() && matches!(i, Island::Pill | Island::Second);
                    let spring = match panel {
                        _ if held || unseen => None,
                        _ if alive && r.w <= s.rect.w && r.h <= s.rect.h => motion.island_back(),
                        _ if alive => motion.island(),
                        None if r.w <= s.rect.w && r.h <= s.rect.h => motion.retreat(),
                        _ => motion.panel(),
                    };
                    s.update(&cx, &what, *r, dirty, spring)?;
                    if opens || held {
                        s.glass.lift(0.0, motion.feedback())?;
                        s.glass.swell(false, motion.island())?;
                        // Panels lie above the other islands.
                        if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                            self.bars.Children()?.Remove(&c.visual)?;
                            self.bars.Children()?.InsertAtTop(&c.visual)?;
                        }
                    }
                    if *i == Island::Apps {
                        s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                    }
                    self.bar.push((*i, s));
                }
                None if *i == Island::Second && !first => {
                    // It comes out of the end of the large one, still joined to it for a moment.
                    let from = self.bar.iter().chain(&old).find(|b| b.0 == Island::Pill).map(|b| b.1.rect);
                    let start = from.map_or(*r, |p| rect(p.right() - r.w - 1.0, r.y, r.w, r.h));
                    let mut s = Surface::new(&cx, &self.style, size, &what, start, (0.5, 0.0))?;
                    let c = Carrier::new(&self.gfx, &s.glass)?;
                    let pill = self.carriers.iter().find(|c| c.0 == Island::Pill).map(|c| &c.1.visual);
                    match pill {
                        Some(p) => self.bars.Children()?.InsertBelow(&c.visual, p)?,
                        None => self.bars.Children()?.InsertAtTop(&c.visual)?,
                    }
                    if self.side.shows(*i) {
                        s.glass.show()?;
                    } else {
                        c.stow()?;
                        s.glass.show()?;
                    }
                    s.update(&cx, &what, *r, 0, motion.island())?;
                    self.carriers.push((*i, c));
                    self.bar.push((*i, s));
                }
                None => {
                    let s = Surface::new(&cx, &self.style, size, &what, *r, anchor_at(st.edge(*i)))?;
                    let c = Carrier::new(&self.gfx, &s.glass)?;
                    if *i == Island::Menu {
                        self.bars.Children()?.InsertAtBottom(&c.visual)?;
                    } else {
                        self.bars.Children()?.InsertAtTop(&c.visual)?;
                    }
                    if first || !self.side.shows(*i) {
                        c.stow()?;
                        s.glass.show()?;
                    } else {
                        s.glass.pop_in(px(*r, self.scale).center_point(), 0.92, motion.popover())?;
                    }
                    self.carriers.push((*i, c));
                    self.bar.push((*i, s));
                }
            }
        }
        if let ([(_, small)], [.., (_, large)]) = (&old.iter().filter(|o| o.0 == Island::Second).collect::<Vec<_>>()[..], &self.bar.iter().filter(|b| b.0 == Island::Pill).collect::<Vec<_>>()[..]) {
            // Back into the large one, wherever that ends now.
            let (r, p) = (small.rect, large.rect);
            small.slip(rect((p.right() - r.w - 1.0).min(r.x), r.y, r.w, r.h), self.scale, motion.island_back())?;
        }
        for (i, s) in old {
            s.glass.pop_out(motion.popover())?;
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }

        // The two are joined as soon as both are there.
        if st.inky(&What::Island(Island::Second)) {
            let of = |i| self.bar.iter().find(|b| b.0 == i).map(|b| &b.1);
            if let (Some(a), Some(b)) = (of(Island::Pill), of(Island::Second)) {
                b.join(a, layout::split(st) * self.scale)?;
            }
        }
        if first {
            self.carry(st, motion, None, |i| self.side.shows(i).then_some(true));
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };

        // What floats: at most one popover, one sheet, one menu, one tooltip.
        let floating = |p: &Option<Panel>, sheet: bool| p.clone().filter(|p| grows_from(st, &p.what).is_none() && in_the_middle(&p.what) == sheet);
        let dock = layout::dock(st, cx.ctx);
        let island = places.iter().find(|i| i.0 == Island::Apps).map_or(Rect::default(), |i| i.1);
        let lens_x = self.lens_x;
        let apps = places.iter().find(|i| i.0 == Island::Apps && st.cfg.bar.magnify).map(|i| i.1);
        let beside = |p: &Panel| sub.as_ref() == Some(p);
        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, cx.ctx, &p.what);
            match &p.what {
                What::Welcome(n) => views::welcome::place(cx.ctx, *n, s),
                w if in_the_middle(w) => layout::middle(cx.ctx, s),
                What::Menu(_) if beside(p) => layout::beside(cx.ctx, p.from, s),
                What::Menu(Menu::Choices) => layout::over(cx.ctx, p.from, s, views::menu::middle_of(st, st.choices.iter().position(|c| c.1).unwrap_or(0))),
                What::Menu(_) => layout::at(st, cx.ctx, p.from.x, p.from.y, s),
                What::Centre => layout::corner(cx.ctx, s),
                What::Home | What::Quick(_) if st.mac() => layout::corner(cx.ctx, s),
                What::Start | What::Clips | What::Emoji if st.mac() => layout::spotlight(cx.ctx, s),
                What::Label(_) if layout::on_dock(st, cx.ctx, p.from.cx(), p.from.cy()) => name_place(st, cx.ctx, &dock, island, p.from, lens_x, s),
                What::Stack(key, dir) => {
                    let mid = dock.along(p.from.cx(), p.from.cy());
                    let r = layout::by_dock(st, cx.ctx, mid, s, 10.0);
                    if views::stack::way(st, key, dir) == Spread::Fan {
                        views::stack::fan_place(mid, r.bottom() + 4.0, s, cx.ctx.w)
                    } else {
                        r
                    }
                }
                What::Windows(_) if st.mac() => layout::by_dock(st, cx.ctx, dock.along(p.from.cx(), p.from.cy()), s, 10.0),
                What::Tip(_) | What::Label(_) if st.mac() => layout::above(st, cx.ctx, p.from, s, 9.0),
                // Magnified apps reach above the bar.
                What::Tip(_) => layout::above(st, cx.ctx, p.from, s, if apps.is_some_and(|a| a.contains(p.from.cx(), p.from.cy())) { 19.0 } else { 9.0 }),
                _ => layout::above(st, cx.ctx, p.from, s, 10.0),
            }
        };
        let slots = [
            (&mut self.pop, floating(&panel, false), anchor_at(pop_edge)),
            (&mut self.sheet, floating(&panel, true), (0.5, 0.5)),
            (&mut self.menu, menu, (0.0, 0.0)),
            (&mut self.sub, sub.clone(), (0.0, 0.0)),
            (&mut self.tip, tip.clone(), anchor_at(tip_edge)),
        ];
        let fan = |w: &What| matches!(w, What::Stack(key, dir) if views::stack::way(st, key, dir) == Spread::Fan);
        for (slot, want, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    let jump = matches!(p.what, What::Menu(_)) && s.what != p.what;
                    s.update(&cx, &p.what, r, dirty, if jump { None } else { motion.follow().filter(|_| s.what == p.what).or(motion.panel()) })?;
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let s = Surface::new(&cx, &self.style, size, &p.what, r, anchor)?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    let at = match &p.what {
                        What::Menu(_) if beside(&p) => (r.x, p.from.cy()),
                        What::Menu(Menu::Choices) => (p.from.cx(), p.from.cy()),
                        What::Menu(_) => (p.from.x, p.from.y),
                        _ if anchor == (0.5, 0.5) => (r.cx(), r.cy()),
                        // The point of it that is nearest to what it belongs to.
                        _ if anchor.1 == 0.5 => (r.x + r.w * anchor.0, p.from.cy()),
                        _ => (p.from.cx(), r.y + r.h * anchor.1),
                    };
                    let time = if p.what == What::Switcher { motion.popover().mul_f32(0.6) } else { motion.popover() };
                    // Menus are simply there: whoever opens one is already on the way to a line of it.
                    // The rest moves by the same distance, however large it is.
                    if fan(&p.what) {
                        s.page.unfold(&cx, views::stack::root((r.w, r.h)), true)?;
                    }
                    let (small, time) =
                        if matches!(p.what, What::Menu(_) | What::Tip(_) | What::Label(_)) || fan(&p.what) { (1.0, time.mul_f32(0.6)) } else { (1.0 - (16.0 / r.h.max(r.w)).min(0.08), time) };
                    if p.what == What::Centre {
                        s.glass.come_in(56.0 * self.scale, time.mul_f32(1.4))?;
                    } else {
                        s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), small, time)?;
                    }
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    if fan(&s.what) {
                        s.page.unfold(&cx, views::stack::root((s.rect.w, s.rect.h)), false)?;
                    }
                    let chosen = shown.chosen && matches!(s.what, What::Menu(_)) && !motion.reduced;
                    // The line that was chosen blinks once before the menu goes.
                    let after = if chosen { s.page.blink()? } else { Duration::ZERO };
                    s.glass.pop_out_after(motion.popover().mul_f32(0.9), after)?;
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        if let (Some(s), Some(_)) = (&self.sub, &self.menu) {
            s.glass.on_glass(true, &self.style)?;
        }
        if let Some(m) = &self.menu {
            let under = self.bar.iter().filter(|b| self.side.shows(b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet].into_iter().flatten());
            m.glass.on_glass(under.into_iter().any(|s| s.rect.meets(&m.rect)), &self.style)?;
        }
        self.lay_out(st, motion, shown.piece, dirty)?;
        self.tip_from = tip.as_ref().filter(|_| st.mac() && tip_edge != Edge::Top).map(|p| (p.from, self.tip.as_ref().map_or((0.0, 0.0), |s| (s.rect.w, s.rect.h))));
        self.windows_here(motion);
        self.haul(st, motion, shown.cargo.as_ref(), shown.aim.as_ref(), dirty)?;
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        self.mask(st);
        Ok(())
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let (w, h) = views::widgets::PREVIEW;
        let r = rect(x - c.grip.0, y - c.grip.1, w, h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, aim: Option<&Aim>, dirty: u32) -> Result<()> {
        if cargo.is_none() && aim.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win), self.card(c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, &self.style, size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.cargo = Some(s);
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                s.glass.pop_out(motion.popover())?;
                self.leaving.push((s, None));
                self.pics.clear();
                self.show_pictures(st);
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            self.pics = self.wanted_pictures();
            self.show_pictures(st);
        }

        let k = self.scale;
        let here = |r: Rect| r.offset(-self.m.x as f32, -self.m.y as f32);
        let to = cargo.and_then(|c| c.to).map(|l| (l.monitor, l.seen)).or(aim.map(|a| (a.monitor, a.seen)));
        let to = to.filter(|t| t.0 == self.m.id).map(|t| here(t.1).inset(3.0 * k, 3.0 * k));
        // It opens out of the picture, or out of the window itself.
        let out_of = card.as_ref().map(|c| px(c.1, k)).or(aim.map(|a| here(a.now)));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, size, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, size, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    if let (None, Some(r)) = (f.at(), out_of) {
                        f.go(r, 15.0 * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self, st: &State) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let edge = if st.mac() { st.cfg.bar.side } else { st.cfg.bar.edge };
        let r = match edge {
            Edge::Bottom => rect(r.x, r.y, r.w, self.ctx.h - r.y),
            Edge::Top => rect(r.x, 0.0, r.w, r.bottom()),
            Edge::Left => rect(0.0, r.y, r.right(), r.h),
            Edge::Right => rect(r.x, r.y, self.ctx.w - r.x, r.h),
        };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand.
    fn pictures(&mut self, motion: Motion) {
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.pics.clear();
            self.thumbs_at = None;
        } else {
            self.thumbs_at = Some(Instant::now() + if self.sheet.is_some() { motion.content_out() / 2 } else { motion.popover() });
        }
    }
    fn wanted_pictures(&self) -> Vec<Shot> {
        let k = self.scale;
        let shot = |s: &Surface, h: isize, r: Rect| Shot { source: h, at: px(r.offset(s.rect.x, s.rect.y), k), radius: 9.0 * k, mark: None };
        [&self.sheet, &self.pop, &self.cargo].into_iter().flatten().flat_map(|s| s.page.out.thumbs.iter().map(move |(h, r)| shot(s, *h, *r))).collect()
    }
    /// The minimised windows of the dock, as its page has them.
    fn windows_here(&mut self, motion: Motion) {
        let now = Instant::now();
        let list = self.bar.iter().find(|b| b.0 == Island::Apps).map(|b| b.1.page.out.minis.clone()).unwrap_or_default();
        let mut old = std::mem::take(&mut self.minis);
        for (win, r, icon) in list {
            let to = [r.x, r.y, r.w, r.h];
            let m = match old.iter().position(|m| m.win == win) {
                Some(i) => {
                    let mut m = old.swap_remove(i);
                    for (a, v) in m.at.iter_mut().zip(to).filter(|(a, v)| a.target() != *v) {
                        a.go(now, v, motion.follow());
                    }
                    m.icon = icon;
                    m
                }
                None => Mini { win, at: to.map(Animated::new), icon, seen: now + FLIGHT },
            };
            self.minis.push(m);
        }
    }
    /// Is something still on its way whose picture has to go along? Then this wants to be told of every frame.
    pub fn restless(&self, now: Instant) -> bool {
        self.side == Side::Here && !self.minis.is_empty() && {
            let glass = self.bar.iter().find(|b| b.0 == Island::Apps).is_some_and(|b| !b.1.glass.settled(now));
            glass || self.lens.now(now).2 || self.minis.iter().any(|m| m.at.iter().any(|a| !a.settled(now)))
        }
    }
    /// All live pictures at their places.
    fn show_pictures(&mut self, st: &State) {
        let (now, k) = (Instant::now(), self.scale);
        let mut list = self.pics.clone();
        if let Some((_, s)) = self.bar.iter().find(|b| b.0 == Island::Apps && self.side == Side::Here && !self.minis.is_empty()) {
            let d = layout::dock(st, self.ctx);
            let (left, top) = s.origin(now);
            let (x, on, _) = self.lens.now(now);
            for m in self.minis.iter().filter(|m| now >= m.seen) {
                let [x0, y0, w, h] = m.at.map(|a| a.value(now));
                let r = d.under(rect(x0, y0, w, h), x / k, if st.cfg.bar.magnify { on } else { 0.0 });
                let at = rect(left + r.x * k, top + r.y * k, r.w * k, r.h * k);
                // The app it belongs to, in the corner.
                let n = r.w.max(r.h) * k * 0.44;
                let mark = m.icon.clone().map(|b| (b, rect(at.right() - n * 0.78, at.bottom() - n * 0.78, n, n)));
                list.push(Shot { source: m.win, at, radius: 3.5 * k * r.w / w.max(1.0), mark });
            }
        }
        self.thumbs.show(&self.gfx, &list);
    }
    /// The middle of something in the dock as it is seen just now, for what opens above it.
    pub fn risen(&self, st: &State, from: Rect) -> (f32, f32) {
        let (d, island) = (layout::dock(st, self.ctx), self.island(Island::Apps).unwrap_or_default());
        let r = from.offset(-island.x, -island.y);
        let r = self.lens_x.filter(|_| st.cfg.bar.magnify).map_or(r, |x| d.under(r, x, 1.0));
        let (x, y) = if d.upright() { (from.cx(), r.cy() + island.y) } else { (r.cx() + island.x, from.cy()) };
        (x, y)
    }
    /// Where a window goes when it is minimised, on the desktop.
    pub fn landing(&self, st: &State, h: isize) -> Option<Rect> {
        let k = self.scale;
        let s = self.surface(Slot::Bar(Island::Apps))?;
        let r = if let Some(m) = s.page.out.minis.iter().find(|m| m.0 == h) {
            m.1.offset(s.rect.x, s.rect.y)
        } else if st.mac() && !st.cfg.bar.minimise {
            layout::next_small(st, self.ctx)
        } else {
            let id = st.owner.get(&h)?;
            let r = s.page.out.spots.iter().find(|p| matches!(&p.act, Act::App(a) if a == id))?.r;
            let n = r.w.min(r.h) * 0.8;
            r.center(n, n).offset(s.rect.x, s.rect.y)
        };
        Some(px(r, k).offset(self.m.x as f32, self.m.y as f32))
    }

    /// Take clicks exactly where there is glass.
    fn mask(&mut self, st: &State) {
        let k = self.scale;
        let mut v: Vec<_> = vec![];
        if self.side != Side::Here && !self.kept_off {
            // A thread at the edge brings the bar back.
            let (w, h) = (self.m.w, self.m.h);
            v.push(match Self::hiding(st) {
                Edge::Bottom => (0, h - 2, w, h, 0),
                Edge::Top => (0, 0, w, 2, 0),
                Edge::Left => (0, 0, 2, h, 0),
                Edge::Right => (w - 2, 0, w, h, 0),
            });
        }
        if !self.kept_off {
            let (w, h) = (self.m.w, self.m.h);
            for (i, _) in st.cfg.bar.corners.iter().enumerate().filter(|c| *c.1 != rancor_core::config::Corner::Off) {
                let (x, y) = ((w - 2) * (i as i32 % 2), (h - 2) * (i as i32 / 2));
                v.push((x, y, x + 2, y + 2, 0));
            }
        }
        let resting: Vec<Rect> = self.bar.iter().filter(|b| self.side.shows(b.0) && matches!(b.1.what, What::Island(_))).map(|b| b.1.rect).collect();
        for r in resting {
            let r = px(self.to_the_edge(st, r), k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        for s in self.bar.iter().filter(|b| self.side.shows(b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu, &self.sub].into_iter().flatten()) {
            let r = px(s.rect, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(&s.what, s.rect.h) * k) as i32));
        }
        if v != self.region {
            win::region(self.input, &v);
            self.region = v;
        }
    }

    /// The part between the middle of an island and the edge of the screen. It belongs to the island
    /// too: the edge is easy to hit, and the pointer is there when it has called the bar.
    fn to_the_edge(&self, st: &State, r: Rect) -> Rect {
        let edge = if st.mac() && r.y > layout::MENU_H {
            // A notification does not reach up to the menu bar.
            if !layout::on_dock(st, self.ctx, r.cx(), r.cy()) {
                return r;
            }
            st.cfg.bar.side
        } else if st.mac() {
            Edge::Top
        } else {
            st.cfg.bar.edge
        };
        match edge {
            Edge::Bottom => rect(r.x, r.cy(), r.w, self.ctx.h - r.cy()),
            Edge::Top => rect(r.x, 0.0, r.w, r.cy()),
            Edge::Left => rect(0.0, r.y, r.cx(), r.h),
            Edge::Right => rect(r.cx(), r.y, self.ctx.w - r.cx(), r.h),
        }
    }

    fn edge_of_bar(&self, st: &State, r: Rect) -> Edge {
        if st.mac() && layout::on_dock(st, self.ctx, r.cx(), r.cy()) {
            st.cfg.bar.side
        } else {
            Edge::Top
        }
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Sub => self.sub.as_ref(),
            Slot::Menu => self.menu.as_ref(),
            Slot::Sheet => self.sheet.as_ref(),
            Slot::Pop => self.pop.as_ref(),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &b.1),
            Slot::Low(p) => self.low.as_ref()?.all.iter().find(|b| b.0 == p).map(|b| &b.1),
        }
    }
    /// Do something to a surface that may paint.
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let surface = match s {
            Slot::Sub => self.sub.as_mut(),
            Slot::Menu => self.menu.as_mut(),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
            Slot::Low(p) => self.low.as_mut()?.all.iter_mut().find(|b| b.0 == p).map(|b| &mut b.1),
        }?;
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        if self.lower {
            return self.low.as_ref()?.all.iter().rev().find_map(|(p, s)| s.local(x, y).map(|(lx, ly)| (Slot::Low(*p), s.page.hit(lx, ly))));
        }
        let mut slots = vec![Slot::Sub, Slot::Menu, Slot::Sheet, Slot::Pop];
        // An open panel covers its neighbours.
        let (open, rest): (Vec<_>, Vec<_>) = self.bar.iter().filter(|b| self.side.shows(b.0)).partition(|b| !matches!(b.1.what, What::Island(_)));
        // The menu bar lies under the others.
        slots.extend(open.into_iter().chain(rest.into_iter().rev()).map(|b| Slot::Bar(b.0)));
        slots.into_iter().find_map(|s| {
            let f = self.surface(s)?;
            let below = || {
                matches!(f.what, What::Island(_)).then(|| self.to_the_edge(st, f.rect)).filter(|e| e.contains(x, y)).map(|_| {
                    if self.edge_of_bar(st, f.rect).upright() {
                        (f.rect.w / 2.0, y - f.rect.y)
                    } else {
                        (x - f.rect.x, f.rect.h / 2.0)
                    }
                })
            };
            let (lx, ly) = f.local(x, y).or_else(below)?;
            Some((s, f.page.hit(lx, ly)))
        })
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        Some((f.page.spot(p)?, f.page.place(p)?.offset(f.rect.x, f.rect.y)))
    }
    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    /// The pointer is over the apps, at a point in units of the interface, or no longer there.
    pub fn magnify(&mut self, st: &State, at: Option<(f32, f32)>, motion: Motion) {
        if at.is_none() && self.lens_x.is_none() {
            return;
        }
        let was = self.lens_x.is_some();
        let left = self.island(Island::Apps).unwrap_or_default();
        let d = st.mac().then(|| layout::dock(st, self.ctx));
        let along = |(x, y): (f32, f32)| d.map_or(x - left.x, |d| d.held(d.along(x - left.x, y - left.y)));
        self.lens_x = at.map(along);
        if let (Some(d), Some((_, s))) = (d, self.bar.iter().find(|b| b.0 == Island::Apps && st.cfg.bar.magnify && !motion.reduced)) {
            // The icons make room for each other, and so does the glass around them.
            let (a, b) = self.lens_x.map_or((0.0, 0.0), |x| d.spread(x));
            let _ = s.widen(if d.upright() { [0.0, a, 0.0, b] } else { [a, 0.0, b, 0.0] }, self.scale, motion.follow());
        }
        if let Some(x) = self.lens_x {
            let _ = self.lens.follow(x * self.scale);
        }
        if was != self.lens_x.is_some() {
            let _ = self.lens.strength(self.lens_x.is_some() as u8 as f32, motion.popover());
        }
        // The name goes along with its icon.
        if let (Some((from, size)), Some(d), Some(s)) = (self.tip_from, d, self.tip.as_mut()) {
            let r = name_place(st, self.ctx, &d, left, from, self.lens_x, size);
            let _ = s.slide(r, self.scale);
        }
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        for (_, s) in &self.bar {
            s.page.levels(v, time);
        }
    }
    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.side.shows(b.0) && b.1.page.has_wave())
    }

    /// Send islands over the edge (`false`) or bring them back (`true`), in a wave that starts at
    /// `from`, a place along the bar, or ends there. Returns how long the last one is on its way.
    fn carry(&self, st: &State, motion: Motion, from: Option<f32>, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let x = from.unwrap_or(self.ctx.w / 2.0);
        // The dock with what may have grown on it.
        let deep = if st.mac() { layout::dock(st, self.ctx).h + layout::DOCK_GAP + 30.0 } else { 76.0 } * self.scale;
        let aside = |i: Island| match st.edge(i) {
            Edge::Bottom => (0.0, deep),
            Edge::Top => (0.0, -76.0 * self.scale),
            Edge::Left => (-deep, 0.0),
            Edge::Right => (deep, 0.0),
        };
        let dy = |i: Island| aside(i).1;
        // The pill alone comes out from below itself.
        let far = |r: Rect| if self.alone { 0.0 } else { (r.x - x).max(x - r.right()).max(0.0) };
        let list: Vec<_> = self.bar.iter().filter_map(|(i, s)| Some((*i, s, &self.carriers.iter().find(|c| c.0 == *i)?.1, which(*i)?))).collect();
        let (first, last) = list.iter().map(|l| far(l.1.rect)).fold((f32::MAX, 0.0f32), |a, f| (a.0.min(f), a.1.max(f)));
        let mut longest = Duration::ZERO;
        for (i, s, c, on) in list {
            let f = far(s.rect);
            // Gathered under the pointer, from where they spread out.
            let pull = if self.alone { 0.0 } else { ((x - s.rect.cx()) * 0.24).clamp(-150.0, 150.0) * self.scale };
            let _ = if on {
                let after = motion.wave(f - first);
                if i == Island::Apps && !st.mac() {
                    let _ = s.page.emerge(&cx, x - s.rect.x, after);
                }
                // What grows from less swings further, so the place of the pointer stands out.
                let near = (1.0 - f / 600.0).max(0.0);
                match st.mac() {
                    true => c.enter(Away { x: aside(i).0, y: dy(i), scale: 1.0 }, motion.retreat(), Duration::ZERO, Duration::ZERO),
                    false => c.enter(Away { x: pull, y: dy(i), scale: 0.66 - 0.36 * near }, motion.emerge(near), after, motion.content_out()),
                }
            } else {
                // The furthest go first, the last one is where the pointer was.
                let after = motion.wave((last - f) * 0.4);
                longest = longest.max(after);
                match st.mac() {
                    true => c.leave(Away { x: aside(i).0, y: dy(i), scale: 1.0 }, motion.sink(), Duration::ZERO, motion.popover()),
                    false => c.leave(Away { x: pull * 0.6, y: dy(i), scale: 0.72 }, motion.sink(), after, motion.popover()),
                }
            };
        }
        longest + motion.popover()
    }

    /// Step aside, or come back. `from`: where along the bar the pointer is, if it is on this screen.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Side, from: Option<f32>) {
        let was = std::mem::replace(&mut self.side, side);
        if was == side {
            return;
        }
        // Pictures of windows cannot go along, so they are gone first and come back last.
        let back = Instant::now() + Duration::from_millis(240);
        self.minis.iter_mut().for_each(|m| m.seen = back);
        if side.shows(Island::Pill) {
            let alone = side == Side::Pill && !st.mac();
            self.unseen |= !was.shows(Island::Pill) && self.alone != alone;
            self.alone = alone;
        }
        let time = self.carry(st, motion, from, |i| Some(side.shows(i)).filter(|on| *on != was.shows(i)));
        if side == Side::Gone {
            // Gone from the screen altogether, so the system can hand it to the video or the game.
            self.hide_at = Some(Instant::now() + time + Duration::from_millis(60));
        } else if was == Side::Gone {
            self.wake();
        }
        self.show_pictures(st);
        self.mask(st);
    }
    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    pub fn keep_off(&mut self, st: &State, on: bool) {
        if std::mem::replace(&mut self.kept_off, on) != on {
            self.mask(st);
        }
    }
    /// An island rises to meet the pointer.
    pub fn lift(&self, st: &State, i: Island, up: bool, motion: Motion) {
        if st.island() && matches!(i, Island::Pill | Island::Second) {
            if let Some(s) = self.surface(Slot::Bar(i)).filter(|s| !up || matches!(s.what, What::Island(_))) {
                let _ = s.glass.swell(up && !motion.reduced, motion.island());
            }
            return;
        }
        let Some(s) = self.surface(Slot::Bar(i)).filter(|s| i != Island::Apps && !st.mac() && (!up || matches!(s.what, What::Island(_)))) else { return };
        let dy = if st.cfg.bar.edge == Edge::Bottom { -3.0 } else { 3.0 } * self.scale;
        let _ = s.glass.lift(if up && !motion.reduced { dy.round() } else { 0.0 }, motion.follow());
    }
    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            // By its lower part, so that the place it goes to can be seen.
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * 0.86), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.flights.push((v.root, Instant::now() + time));
    }
    /// The picture of a screenshot flies from the pointer into the pill. Says when it is there; `None`
    /// if it cannot go.
    pub fn fly(&mut self, st: &State, motion: Motion, f: &Flight) -> Option<Duration> {
        let (b, at) = (&f.picture, f.at);
        let time = motion.flight();
        let k = self.scale;
        let pill = self.surface(Slot::Bar(Island::Pill)).filter(|s| !time.is_zero() && self.side.shows(Island::Pill) && matches!(s.what, What::Island(_)))?.rect;
        let to = px(views::bar::shot_place(st)?.offset(pill.x, pill.y), k);
        // As large as the pointer can hold, and all of it on the screen.
        let w = (f.width * k).min(self.m.w as f32 / 3.0);
        let h = w * to.h / to.w;
        let on = |at: i32, size: f32, all: i32| (at as f32 - size / 2.0).clamp(12.0 * k, (all as f32 - size - 12.0 * k).max(12.0 * k));
        let from = rect(on(at.0 - self.m.x, w, self.m.w), on(at.1 - self.m.y, h, self.m.h), w, h);
        let v = rancor_compose::play::fly(&self.gfx, b, k, from, to, views::bar::SHOT_ROUND * k, f.fresh, time).ok()?;
        self.panels.Children().and_then(|c| c.InsertAtTop(&v)).ok()?;
        self.flights.push((v, Instant::now() + time));
        Some(time)
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.side.shows(i)) {
            let _ = s.glass.press(true, None).and_then(|_| s.glass.press(false, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn vanish(&self, gone: bool) {
        win::visible(self.input, !gone);
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, st: &State, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.sub, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            soon(s.tick(now));
        }
        for (_, s) in self.low.iter_mut().flat_map(|l| &mut l.all) {
            soon(s.tick(now));
        }
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None if matches!(s.what, What::Piece(_)) => self.low.as_ref().map_or(Ok(()), |l| l.root.Children().and_then(|k| k.Remove(&s.glass.root))),
                    None => self.panels.Children().and_then(|k| k.Remove(&s.glass.root)),
                };
            }
            keep
        });
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            self.pics = self.wanted_pictures();
        }
        // Costs nothing when all of them are where they were.
        self.show_pictures(st);
        soon(self.thumbs_at);
        soon(self.minis.iter().map(|m| m.seen).filter(|t| *t > now).min());
        let panels = &self.panels;
        self.flights.retain(|(v, t)| {
            if now >= *t {
                let _ = panels.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        soon(self.flights.iter().map(|f| f.1).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            win::visible(self.show, false);
        }
        soon(self.hide_at);
        next
    }
    pub fn raise(&self) {
        if self.side != Side::Gone {
            win::raise(self.show);
            win::raise(self.input);
        }
    }
}

/// The name of something in the dock stands next to it, as large as it is just now.
fn name_place(st: &State, ctx: Ctx, d: &layout::Dock, island: Rect, from: Rect, lens_x: Option<f32>, s: (f32, f32)) -> Rect {
    let r = from.offset(-island.x, -island.y);
    let mid = lens_x.filter(|_| st.cfg.bar.magnify).map_or(d.along(r.cx(), r.cy()), |x| {
        let r = d.under(r, x, 1.0);
        d.along(r.cx(), r.cy())
    });
    let r = layout::by_dock(st, ctx, mid + d.along(island.x, island.y), s, layout::clear_of(st, d));
    // It does not jump from one whole unit to the next.
    match d.upright() {
        true => rect(r.x, r.y + mid.fract(), r.w, r.h),
        false => rect(r.x + mid.fract(), r.y, r.w, r.h),
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        if self.show == 0 {
            // Somebody else has the windows.
            return;
        }
        self.clear_out();
        self.strips = [None, None];
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Pill);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        assert!(Side::Pill.shows(Island::Pill) && !Side::Pill.shows(Island::Apps));
    }
}
