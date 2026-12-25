//! Where the islands of one screen go.
use crate::state::{Pill, State};
use crate::ui::Ctx;
use crate::views::bar;
use rancor_compose::painter::Shared;
use rancor_core::config::{Edge, Hide, Island};
use rancor_core::layout::{fit_apps, grow, row, Item, Placed};
use rancor_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 5.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// The menu bar of the other style.
pub const MENU_H: f32 = 28.0;
/// Room at both ends of the dock, a line between its parts, and its distance from the edge of the screen.
pub const DOCK_PAD: f32 = 9.0;
pub const DOCK_SEP: f32 = 17.0;
pub const DOCK_GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock {
    pub icon: f32,
    /// An icon with the space to the next one.
    pub slot: f32,
    pub w: f32,
    pub h: f32,
    /// How large an icon gets right under the pointer.
    pub growth: f32,
}
impl Dock {
    /// How far from the pointer icons still grow.
    pub fn reach(&self) -> f32 {
        self.slot * 2.4
    }
    /// What it gets wider by at both ends while the pointer is at `x` of it: as far as the icons there are pushed aside.
    pub fn spread(&self, x: f32) -> (f32, f32) {
        let r = self.reach();
        let end = |far: f32| {
            let n = (1.0 - far.max(0.0) / r).max(0.0);
            (r * (self.growth - 1.0) * (0.5 - n * n * n * (1.0 - n / 2.0))).round()
        };
        (end(x - DOCK_PAD), end(self.w - DOCK_PAD - x))
    }
}
/// The dock on a screen this wide. With many apps the icons get smaller.
pub fn dock(st: &State, w: f32) -> Dock {
    let places = st.cfg.bar.places as usize;
    let pins = st.tasks.iter().filter(|t| t.pinned).count();
    let lines = places + (pins > 0 && pins < st.tasks.len()) as usize;
    let n = (st.tasks.len() + 1 + 2 * places) as f32;
    let rest = 2.0 * DOCK_PAD + lines as f32 * DOCK_SEP;
    const SPACE: f32 = 1.13;
    let largest = st.cfg.bar.size.round() * SPACE;
    let slot = largest.min((w - 60.0 - rest) / n).max(8.0);
    let icon = (slot / SPACE).round();
    Dock { icon, slot, w: (rest + n * slot).ceil(), h: icon + 20.0, growth: st.cfg.bar.growth }
}
/// Does the pill hang below the menu bar, because it says more than fits in there?
pub fn banner(st: &State) -> bool {
    st.mac() && matches!(st.pill(), Pill::Toast | Pill::Volume | Pill::Phones | Pill::Code | Pill::Shot)
}

fn mac(st: &State, sh: &Shared, ctx: &mut Ctx) -> Vec<(Island, Rect)> {
    ctx.apps = st.tasks.len();
    let c = *ctx;
    let size = |i: Island| bar::size(st, sh, c, i);
    let mut out = vec![(Island::Menu, rect(0.0, 0.0, c.w, MENU_H))];
    let status = size(Island::Status).0;
    let mut x = c.w - status;
    out.push((Island::Status, rect(x, 0.0, status, MENU_H)));
    // What does not fit next to the menus of the app is left out, the first of the list first.
    let least = size(Island::Menu).0 + 16.0;
    let pill = size(Island::Pill);
    let live = !banner(st) && st.pill() != Pill::Idle;
    let reserved = if live { pill.0 + GAP } else { 0.0 };
    for i in st.cfg.bar.order.iter().rev().copied().filter(|i| !i.fixed()) {
        let w = size(i).0;
        if x - w - reserved < least {
            break;
        }
        x -= w;
        out.push((i, rect(x, 0.0, w, MENU_H)));
    }
    if banner(st) {
        out.push((Island::Pill, rect(c.w - pill.0 - 10.0, MENU_H + 10.0, pill.0, pill.1)));
    } else if live && x - reserved >= least {
        out.push((Island::Pill, rect(x - pill.0 - GAP, 0.0, pill.0, MENU_H)));
    }
    let d = dock(st, c.w);
    out.push((Island::Apps, rect(((c.w - d.w) / 2.0).round(), c.h - DOCK_GAP - d.h, d.w, d.h)));
    out
}
/// The strips to be kept free along the top and the bottom edge.
pub fn strips(st: &State, w: f32) -> [f32; 2] {
    let (edge, hide) = (st.cfg.bar.edge, st.cfg.bar.hide);
    match st.mac() {
        true => [MENU_H, if hide == Hide::Never { dock(st, w).h + 2.0 * DOCK_GAP } else { 0.0 }],
        _ if hide != Hide::Never => [0.0; 2],
        _ if edge == Edge::Top => [STRIP, 0.0],
        _ => [0.0, STRIP],
    }
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    if st.mac() {
        return mac(st, sh, ctx);
    }
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let mut items: Vec<_> = order.iter().filter(|i| **i != Island::Menu).map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // The apps take what the others leave.
    let n = st.tasks.len();
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (10.0 + bar::SLOT, ctx.w - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    let mut placed = row(&items, ctx.w, GAP);
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let line = if bottom { ctx.h - MARGIN - bar::PILL_H / 2.0 } else { MARGIN + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::size(st, sh, *ctx, Island::Pill).1,
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    if st.mac() {
        let y = if from.cy() > ctx.h / 2.0 { from.y.min(ctx.h - DOCK_GAP - dock(st, ctx.w).h) - gap - s.1 } else { from.bottom().max(MENU_H) + gap.min(7.0) };
        return rect(x, y.clamp(MENU_H + 2.0, (ctx.h - s.1 - MARGIN).max(MENU_H + 2.0)), s.0, s.1);
    }
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    if st.mac() {
        if y > ctx.h - DOCK_GAP - dock(st, ctx.w).h {
            let d = dock(st, ctx.w);
            return above(st, ctx, rect(x, ctx.h - 1.0, 0.0, 0.0), s, if st.cfg.bar.magnify { d.icon * (d.growth - 1.0) } else { 8.0 });
        }
        // Menus hang from their titles.
        let y = if y <= MENU_H { MENU_H + 3.0 } else { y };
        let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
        return rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1);
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// On top of what it was opened from, so that `middle` of it, where the present choice is, does not seem to move.
pub fn over(ctx: Ctx, from: Rect, s: (f32, f32), middle: f32) -> Rect {
    let x = (from.right() + 4.0 - s.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    rect(x, (from.cy() - middle).clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// Under the right end of the menu bar.
pub fn corner(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(ctx.w - s.0 - 8.0, MENU_H + 7.0, s.0, s.1)
}
/// Where one looks for something: in the middle, but higher up.
pub fn spotlight(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), (ctx.h * 0.15).min(ctx.h - s.1 - 90.0).max(MENU_H + 8.0).round(), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rancor_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = rancor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false };
        let mut st = State::new(Default::default(), look);
        st.cfg.bar.edge = Edge::Bottom;
        (Ctx { apps: 0, monitor: 0, w, h }, st)
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_open_below_a_bar_at_the_top() {
        let (ctx, mut st) = screen(1366.0, 768.0);
        st.cfg.bar.edge = Edge::Top;
        let bar = islands(&st, &shared(), &mut ctx.clone(), None);
        assert!(bar.iter().all(|(_, r)| r.y >= MARGIN && r.bottom() <= STRIP), "{bar:?}");
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, MARGIN, 40.0, bar::H), (400.0, 600.0), 10.0);
            assert!(r.y >= MARGIN + bar::PILL_H && r.bottom() <= ctx.h && r.x >= MARGIN && r.right() <= ctx.w - MARGIN, "{r:?}");
        }
    }
    #[test]
    fn a_menu_bar_and_a_dock_fit_on_any_screen() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1536.0, 864.0), (1280.0, 720.0), (1080.0, 1920.0)] {
            for n in [0, 6, 14, 60] {
                let (mut ctx, mut st) = screen(w, h);
                st.cfg.bar.style = rancor_core::config::Style::Mac;
                st.cfg.bar.order = Island::ALL.to_vec();
                st.tasks = (0..n).map(|i| rancor_core::tasks::Task { id: format!("{i}"), windows: vec![], pinned: i < 4 }).collect();
                let v = islands(&st, &sh, &mut ctx, None);
                let place = |i: Island| v.iter().find(|x| x.0 == i).map(|x| x.1);
                assert_eq!(place(Island::Menu), Some(rect(0.0, 0.0, w, MENU_H)));
                let dock = place(Island::Apps).unwrap();
                assert!(dock.x >= 0.0 && dock.right() <= w && dock.bottom() < h && dock.y > h / 2.0, "{dock:?} with {n} on {w}x{h}");
                assert_eq!(place(Island::Status).unwrap().right(), w);
                assert!(place(Island::Pill).is_none(), "an idle pill has nothing to say there");
                let row: Vec<Rect> = v.iter().filter(|i| !matches!(i.0, Island::Menu | Island::Apps)).map(|i| i.1).collect();
                assert!(row.iter().all(|r| r.x > bar::size(&st, &sh, ctx, Island::Menu).0), "{row:?}");
                assert!(row.windows(2).all(|p| p[1].right() <= p[0].x + 0.01), "{row:?}");
            }
        }
    }
    #[test]
    fn the_dock_gets_wider_where_icons_are_pushed_aside() {
        let (ctx, mut st) = screen(1536.0, 864.0);
        st.tasks = (0..12).map(|i| rancor_core::tasks::Task { id: format!("{i}"), windows: vec![], pinned: false }).collect();
        let d = dock(&st, ctx.w);
        let full = (d.reach() * (d.growth - 1.0) / 2.0).round();
        assert_eq!(d.spread(d.w / 2.0), (full, full));
        assert_eq!(d.spread(DOCK_PAD), (0.0, full));
        // The first icon grows by as much to its left as the glass does.
        let (left, grown) = (d.spread(DOCK_PAD + d.slot / 2.0).0, d.icon * (d.growth - 1.0) / 2.0);
        assert!((left - grown).abs() < 3.0, "{left} for {grown}");
    }
    #[test]
    fn what_opens_from_the_dock_is_above_it() {
        let (ctx, mut st) = screen(1536.0, 864.0);
        st.cfg.bar.style = rancor_core::config::Style::Mac;
        let d = dock(&st, ctx.w);
        for x in [0.0, 700.0, 1536.0] {
            assert!(at(&st, ctx, x, ctx.h - 20.0, (200.0, 300.0)).bottom() < ctx.h - DOCK_GAP - d.h);
            assert_eq!(at(&st, ctx, x, MENU_H, (200.0, 300.0)).y, MENU_H + 3.0);
        }
        assert!(corner(ctx, (400.0, 600.0)).right() < ctx.w && spotlight(ctx, (760.0, 520.0)).y > MENU_H);
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
