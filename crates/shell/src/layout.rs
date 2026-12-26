//! Where the islands of one screen go.
use crate::state::{Pill, State};
use crate::ui::Ctx;
use crate::views::bar;
use rancor_compose::painter::Shared;
use rancor_core::config::{Edge, Hide, Island, Piece};
use rancor_core::dock::{things, Thing};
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
    pub edge: Edge,
}
/// Between an icon and the side of the glass that faces the screen.
const DOCK_TOP: f32 = 9.0;
impl Dock {
    /// How far from the pointer icons still grow.
    pub fn reach(&self) -> f32 {
        self.slot * 2.4
    }
    /// Where the lens is for a pointer at `x`. At the ends it stays over the last icon instead of pushing it away.
    pub fn held(&self, x: f32) -> f32 {
        let end = (DOCK_PAD + self.slot / 2.0).min(self.w / 2.0);
        x.clamp(end, self.w - end)
    }
    /// What it gets wider by at both ends while the pointer is at `x` of it: as far as the icons there are pushed aside.
    pub fn spread(&self, x: f32) -> (f32, f32) {
        let r = self.reach();
        let end = |far: f32| {
            let n = (1.0 - far.max(0.0) / r).max(0.0);
            (r * (self.growth - 1.0) * (0.5 - n * n * n * (1.0 - n / 2.0))).round()
        };
        let x = self.held(x);
        (end(x - DOCK_PAD), end(self.w - DOCK_PAD - x))
    }
    pub fn upright(&self) -> bool {
        self.edge.upright()
    }
    /// How wide and how high it is on the screen. `w` goes along the edge.
    pub fn size(&self) -> (f32, f32) {
        if self.upright() {
            (self.h, self.w)
        } else {
            (self.w, self.h)
        }
    }
    /// The part of the glass from `a` on, `n` long.
    pub fn cell(&self, a: f32, n: f32) -> Rect {
        if self.upright() {
            rect(0.0, a, self.h, n)
        } else {
            rect(a, 0.0, n, self.h)
        }
    }
    /// The icon in the slot that begins at `a`.
    pub fn icon(&self, a: f32) -> Rect {
        let (a, i) = (a + (self.slot - self.icon) / 2.0, self.icon);
        match self.edge {
            Edge::Left => rect(self.h - DOCK_TOP - i, a, i, i),
            Edge::Right => rect(DOCK_TOP, a, i, i),
            _ => rect(a, DOCK_TOP, i, i),
        }
    }
    /// The dot that says that something is open, and the line between two parts, around `mid`.
    pub fn dot(&self, mid: f32, size: f32) -> Rect {
        const DEEP: f32 = 5.0;
        match self.edge {
            Edge::Left => rect(DEEP - size / 2.0, mid - size / 2.0, size, size),
            Edge::Right => rect(self.h - DEEP - size / 2.0, mid - size / 2.0, size, size),
            _ => rect(mid - size / 2.0, self.h - DEEP - size / 2.0, size, size),
        }
    }
    pub fn line(&self, mid: f32) -> Rect {
        let i = self.icon(0.0).inset(3.0, 3.0);
        if self.upright() {
            rect(i.x, mid - 0.5, i.w, 1.0)
        } else {
            rect(mid - 0.5, i.y, 1.0, i.h)
        }
    }
    /// A point of the page as a place along it.
    pub fn along(&self, x: f32, y: f32) -> f32 {
        if self.upright() {
            y
        } else {
            x
        }
    }
    pub fn stand(&self) -> rancor_compose::parts::Stand {
        use rancor_compose::parts::Stand;
        match self.edge {
            Edge::Left => Stand::Left,
            Edge::Right => Stand::Right,
            _ => Stand::Bottom,
        }
    }
    /// Where something that is at `r` of the page ends up while the pointer is at `x` along it.
    pub fn under(&self, r: Rect, x: f32, k: f32) -> Rect {
        let mid = self.along(r.cx(), r.cy());
        let (s, by) = rancor_core::dock::lens(mid, x, k, self.reach(), self.growth);
        let i = self.icon(0.0);
        let ground = match self.edge {
            Edge::Left => i.x,
            Edge::Right => i.right(),
            _ => i.bottom(),
        };
        let far = |a: f32| ground + (a - ground) * s;
        let near = |a: f32| mid + by + (a - mid) * s;
        if self.upright() {
            rect(far(r.x), near(r.y), r.w * s, r.h * s)
        } else {
            rect(near(r.x), far(r.y), r.w * s, r.h * s)
        }
    }
}
/// What stands in the dock.
pub fn in_dock(st: &State) -> Vec<Thing> {
    let pinned: Vec<bool> = st.tasks.iter().map(|t| t.pinned).collect();
    let mut v = things(&pinned, st.cfg.bar.places, st.cfg.bar.stacks.len(), &st.small);
    if let Some(t) = st.gap {
        rancor_core::dock::make_room(&mut v, t);
    }
    v
}
/// What a thing in the dock is called among the pictures there.
pub fn name_of(st: &State, t: Thing) -> String {
    use rancor_core::dock::Line;
    match t {
        Thing::Start => "start:".into(),
        Thing::App(i) => st.tasks[i].id.clone(),
        Thing::Stack(i) => format!("stack:{}", st.cfg.bar.stacks[i].path),
        Thing::Small(h) => format!("win:{h}"),
        Thing::Bin => "bin:".into(),
        Thing::Gap => "gap:".into(),
        Thing::Line(Line::Apps) => "line:apps".into(),
        Thing::Line(Line::Places) => "line:places".into(),
    }
}
/// Each of them, and where its part of the dock begins.
pub fn cells(st: &State, d: &Dock) -> Vec<(Thing, f32)> {
    let mut a = DOCK_PAD;
    let place = |t: Thing| {
        let at = a;
        a += match t {
            Thing::Line(_) => DOCK_SEP,
            t if st.lifted.as_ref().is_some_and(|l| *l == name_of(st, t)) => 0.0,
            _ => d.slot,
        };
        (t, at)
    };
    in_dock(st).into_iter().map(place).collect()
}
/// The dock on a screen this wide. With many apps the icons get smaller.
pub fn dock(st: &State, ctx: Ctx) -> Dock {
    dock_of(st, ctx, &in_dock(st))
}
fn dock_of(st: &State, ctx: Ctx, all: &[Thing]) -> Dock {
    let edge = st.cfg.bar.side;
    let w = if edge.upright() { ctx.h - MENU_H } else { ctx.w };
    let lines = all.iter().filter(|t| matches!(t, Thing::Line(_))).count();
    let gone = st.lifted.as_ref().is_some_and(|l| all.iter().any(|t| name_of(st, *t) == *l));
    let n = (all.len() - lines - gone as usize).max(1) as f32;
    let rest = 2.0 * DOCK_PAD + lines as f32 * DOCK_SEP;
    const SPACE: f32 = 1.13;
    let largest = st.cfg.bar.size.round() * SPACE;
    let slot = largest.min((w - 60.0 - rest) / n).max(8.0);
    let icon = (slot / SPACE).round();
    Dock { icon, slot, w: (rest + n * slot).ceil(), h: icon + 20.0, growth: st.cfg.bar.growth, edge }
}
/// Where the dock is on the screen.
fn dock_place(d: &Dock, ctx: Ctx) -> Rect {
    let (w, h) = d.size();
    let mid = MENU_H + ((ctx.h - MENU_H - h) / 2.0).round();
    match d.edge {
        Edge::Left => rect(DOCK_GAP, mid, w, h),
        Edge::Right => rect(ctx.w - DOCK_GAP - w, mid, w, h),
        _ => rect(((ctx.w - w) / 2.0).round(), ctx.h - DOCK_GAP - h, w, h),
    }
}
/// The place where the next minimised window will be, on the screen.
pub fn next_small(st: &State, ctx: Ctx) -> Rect {
    let mut all = in_dock(st);
    let end = all.iter().position(|t| *t == Thing::Bin).unwrap_or(all.len());
    if !all.contains(&Thing::Line(rancor_core::dock::Line::Places)) {
        all.insert(end, Thing::Line(rancor_core::dock::Line::Places));
    }
    let end = all.iter().position(|t| *t == Thing::Bin).unwrap_or(all.len());
    all.insert(end, Thing::Small(0));
    let d = dock_of(st, ctx, &all);
    let at = DOCK_PAD + all[..end].iter().map(|t| if matches!(t, Thing::Line(_)) { DOCK_SEP } else { d.slot }).sum::<f32>();
    let p = dock_place(&d, ctx);
    d.icon(at).offset(p.x, p.y)
}
/// Does the pill hang below the menu bar, because it says more than fits in there?
pub fn banner(st: &State) -> bool {
    st.mac() && !st.island() && matches!(st.pill(), Pill::Call | Pill::Toast | Pill::Volume | Pill::Phones | Pill::Code | Pill::Shot | Pill::Flash)
}

/// Between the island and the small one next to it.
pub const SPLIT: f32 = 7.0;
/// The same with the corners that flow into the edge.
pub fn split(st: &State) -> f32 {
    SPLIT + if st.notch() { 5.0 } else { 0.0 }
}
fn mac(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    ctx.apps = st.tasks.len();
    let c = *ctx;
    let size = |i: Island| bar::size(st, sh, c, i);
    let mut out = vec![(Island::Menu, rect(0.0, 0.0, c.w, MENU_H))];
    let status = size(Island::Status).0;
    let mut x = c.w - status;
    out.push((Island::Status, rect(x, 0.0, status, MENU_H)));
    // What does not fit next to the menus of the app is left out, the first of the list first.
    let least = (size(Island::Menu).0 + 16.0).max(if st.island() { c.w / 2.0 + crate::views::live::REACH + 20.0 } else { 0.0 });
    let pill = size(Island::Pill);
    let live = !banner(st) && st.pill() != Pill::Idle && !st.island();
    let reserved = if live { pill.0 + GAP } else { 0.0 };
    for i in st.cfg.bar.order.iter().rev().copied().filter(|i| !i.fixed()) {
        let w = size(i).0;
        if x - w - reserved < least {
            break;
        }
        x -= w;
        out.push((i, rect(x, 0.0, w, MENU_H)));
    }
    if st.island() {
        use crate::views::live::TOP;
        let open = grown.filter(|g| g.0 == Island::Pill).map(|g| g.1);
        let (w, h) = open.unwrap_or(pill);
        let r = rect(((c.w - w) / 2.0).round(), if st.notch() { 0.0 } else { TOP }, w, h);
        // The small one first: it comes out from under the other.
        if st.second().is_some() && open.is_none() {
            let s = size(Island::Second);
            out.push((Island::Second, rect(r.right() + split(st), TOP, s.0, s.1)));
        }
        if open.is_some() || st.cfg.island.rest || st.pill() != Pill::Idle {
            out.push((Island::Pill, r));
        }
    } else if banner(st) {
        out.push((Island::Pill, rect(c.w - pill.0 - 10.0, MENU_H + 10.0, pill.0, pill.1)));
    } else if live && x - reserved >= least {
        out.push((Island::Pill, rect(x - pill.0 - GAP, 0.0, pill.0, MENU_H)));
    }
    out.push((Island::Apps, dock_place(&dock(st, c), c)));
    out
}
/// The strips to be kept free: the edge and how much of it. No more than two.
pub fn strips(st: &State, ctx: Ctx) -> [(Edge, f32); 2] {
    let (edge, hide) = (st.cfg.bar.edge, st.cfg.bar.hide);
    match st.mac() {
        true => [(Edge::Top, MENU_H), (st.cfg.bar.side, if hide == Hide::Never { dock(st, ctx).h + 2.0 * DOCK_GAP } else { 0.0 })],
        _ => [(edge, if hide == Hide::Never { STRIP } else { 0.0 }), (Edge::Bottom, 0.0)],
    }
}

/// Where widgets can lie on the desktop: beside the bars.
pub fn ground(st: &State, ctx: Ctx) -> Rect {
    let mut r = rect(0.0, 0.0, ctx.w, ctx.h);
    for (e, h) in strips(st, ctx) {
        match e {
            Edge::Top => _ = r.cut_top(h),
            Edge::Bottom => _ = r.cut_bottom(h),
            Edge::Left => _ = r.cut_left(h),
            Edge::Right => _ = r.cut_right(h),
        }
    }
    r.inset(16.0, 14.0)
}
/// The widgets of the desktop. `held`: one of them on the pointer, and its corner.
pub fn widgets(st: &State, ctx: Ctx, held: Option<(Piece, (f32, f32))>) -> Vec<(Piece, Rect)> {
    let area = ground(st, ctx);
    let all: Vec<_> = st.cfg.desktop.widgets.iter().map(|w| (w, crate::views::centre::piece_size(st, w.piece))).collect();
    let mut out: Vec<(Piece, Rect)> = vec![];
    for (w, s) in &all {
        if let Some((x, y)) = held.filter(|h| h.0 == w.piece).map(|h| h.1) {
            out.push((w.piece, rect(x, y, s.0, s.1)));
        } else if let Some((x, y)) = w.at {
            out.push((w.piece, rect((area.x + (area.w - s.0) * x).round(), (area.y + (area.h - s.1) * y).round(), s.0, s.1)));
        }
    }
    // Icons begin at the other side.
    let right = st.cfg.desktop.on && !st.cfg.desktop.right;
    for (w, s) in &all {
        if !out.iter().any(|o| o.0 == w.piece) {
            let others: Vec<Rect> = out.iter().map(|o| o.1).collect();
            out.push((w.piece, rancor_core::desk::nook(*s, &others, area, right)));
        }
    }
    out
}
/// The same as the settings keep it.
pub fn kept(st: &State, ctx: Ctx, all: &[(Piece, Rect)]) -> Vec<rancor_core::config::Put> {
    let a = ground(st, ctx);
    let part = |v: f32, room: f32| if room > 1.0 { (v / room).clamp(0.0, 1.0) } else { 0.0 };
    all.iter().map(|(p, r)| rancor_core::config::Put { piece: *p, at: Some((part(r.x - a.x, a.w - r.w), part(r.y - a.y, a.h - r.h))) }).collect()
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    if st.mac() {
        return mac(st, sh, ctx, grown);
    }
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let mut items: Vec<_> =
        order.iter().filter(|i| !matches!(i, Island::Menu | Island::Second)).map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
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
        let y = if from.cy() > ctx.h / 2.0 && !st.cfg.bar.side.upright() { from.y.min(ctx.h - DOCK_GAP - dock(st, ctx).h) - gap - s.1 } else { from.bottom().max(MENU_H) + gap.min(7.0) };
        return rect(x, y.clamp(MENU_H + 2.0, (ctx.h - s.1 - MARGIN).max(MENU_H + 2.0)), s.0, s.1);
    }
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// Next to something in the dock, on the side towards the middle of the screen. `mid`: its middle along the dock.
pub fn by_dock(st: &State, ctx: Ctx, mid: f32, s: (f32, f32), gap: f32) -> Rect {
    let d = dock(st, ctx);
    let p = dock_place(&d, ctx);
    let within = |v: f32, least: f32, most: f32| v.clamp(least, most.max(least));
    let y = within(mid - s.1 / 2.0, MENU_H + 2.0, ctx.h - s.1 - MARGIN).round();
    let r = match d.edge {
        Edge::Left => rect(p.right() + gap, y, s.0, s.1),
        Edge::Right => rect(p.x - gap - s.0, y, s.0, s.1),
        _ => rect(within(mid - s.0 / 2.0, MARGIN, ctx.w - s.0 - MARGIN), p.y - gap - s.1, s.0, s.1),
    };
    rect(r.x, r.y.max(MENU_H + 2.0), r.w, r.h)
}
/// Where the dock is, also while it is away.
pub fn dock_rect(st: &State, ctx: Ctx) -> Rect {
    dock_place(&dock(st, ctx), ctx)
}
/// Is this a place in the dock?
pub fn on_dock(st: &State, ctx: Ctx, x: f32, y: f32) -> bool {
    st.mac() && {
        let p = dock_place(&dock(st, ctx), ctx);
        let deep = match st.cfg.bar.side {
            Edge::Left => x <= p.right(),
            Edge::Right => x >= p.x,
            _ => y >= p.y,
        };
        deep && y > MENU_H
    }
}
/// How far what opens from the dock keeps away, so that a grown icon does not reach under it.
pub fn clear_of(st: &State, d: &Dock) -> f32 {
    if st.cfg.bar.magnify {
        (d.icon * (d.growth - 1.0) - DOCK_TOP).max(0.0) + 10.0
    } else {
        8.0
    }
}

/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    if st.mac() {
        if on_dock(st, ctx, x, y) {
            let d = dock(st, ctx);
            return by_dock(st, ctx, d.along(x, y), s, clear_of(st, &d));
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
/// Next to the line of a menu it came out of: `from` is as wide as that menu. To the left if there is no room on the right.
pub fn beside(ctx: Ctx, from: Rect, s: (f32, f32)) -> Rect {
    let right = from.right() - 3.0;
    let x = if right + s.0 > ctx.w - MARGIN { from.x - s.0 + 3.0 } else { right };
    rect(x.max(MARGIN), (from.y - 7.0).clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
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
    fn a_menu_beside_a_menu_stays_on_the_screen() {
        let (ctx, _) = screen(1536.0, 864.0);
        assert_eq!(beside(ctx, rect(100.0, 200.0, 180.0, 28.0), (150.0, 90.0)), rect(277.0, 193.0, 150.0, 90.0));
        assert_eq!(beside(ctx, rect(1340.0, 820.0, 180.0, 28.0), (150.0, 90.0)), rect(1193.0, 864.0 - 90.0 - MARGIN, 150.0, 90.0));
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
                // The island keeps the middle, and nothing else comes close to it.
                let isle = place(Island::Pill).unwrap();
                assert!((isle.cx() - w / 2.0).abs() <= 1.0 && isle.bottom() <= MENU_H, "{isle:?} on {w}");
                let row: Vec<Rect> = v.iter().filter(|i| !matches!(i.0, Island::Menu | Island::Apps | Island::Pill)).map(|i| i.1).collect();
                assert!(row.iter().all(|r| r.x > isle.right() + 20.0 || r.right() == w), "{row:?}");
                st.cfg.island.on = false;
                let v = islands(&st, &sh, &mut ctx, None);
                assert!(!v.iter().any(|x| x.0 == Island::Pill), "an idle pill has nothing to say there");
                assert!(row.iter().all(|r| r.x > bar::size(&st, &sh, ctx, Island::Menu).0), "{row:?}");
                assert!(row.windows(2).all(|p| p[1].right() <= p[0].x + 0.01), "{row:?}");
            }
        }
    }
    #[test]
    fn the_island_opens_from_the_middle_and_a_second_one_stands_beside_it() {
        use crate::state::{Pill, Timer, What};
        use rancor_core::config::Live;
        let sh = shared();
        let (mut ctx, mut st) = screen(1536.0, 864.0);
        st.cfg.bar.style = rancor_core::config::Style::Mac;
        st.cfg.island.shape = rancor_core::config::Outline::Pill;
        let minute = std::time::Duration::from_secs(60);
        st.timer = Some(Timer { total: 60, ends: std::time::Instant::now() + minute, paused: None, focus: false });
        let track = rancor_platform::media::Track {
            app: String::new(),
            title: "Song".into(),
            artist: String::new(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 100.0,
            at: std::time::Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: true,
            sources: 1,
        };
        st.track = Some(track);
        assert_eq!((st.pill(), st.second()), (Pill::Timer, Some(Live::Music)));
        let find = |v: &[(Island, Rect)], i| v.iter().find(|x| x.0 == i).map(|x| x.1);
        let v = islands(&st, &sh, &mut ctx, None);
        let (a, b) = (find(&v, Island::Pill).unwrap(), find(&v, Island::Second).unwrap());
        assert_eq!((b.x - a.right(), b.w, b.h, b.y), (SPLIT, a.h, a.h, a.y));
        // What was clicked comes first, what was hidden stays away until it is over.
        st.first = Some(Live::Music);
        assert_eq!((st.pill(), st.second()), (Pill::Media, Some(Live::Timer)));
        st.hushed.push(Live::Timer);
        assert_eq!((st.pill(), st.second()), (Pill::Media, None));
        let s = crate::views::size(&st, &sh, ctx, &What::Live);
        let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, s)));
        let open = find(&v, Island::Pill).unwrap();
        assert!((open.cx() - 768.0).abs() <= 0.5 && open.y == a.y && (open.w, open.h) == s && find(&v, Island::Second).is_none());
        // As a notch it is part of the edge, and its corners have room beside it.
        st.cfg.island.shape = rancor_core::config::Outline::Notch;
        st.hushed.clear();
        let v = islands(&st, &sh, &mut ctx, None);
        let (a, b) = (find(&v, Island::Pill).unwrap(), find(&v, Island::Second).unwrap());
        assert_eq!((a.y, a.h, b.x - a.right()), (0.0, MENU_H, split(&st)));
        assert!(split(&st) > crate::views::live::radius(a.h) * 0.55 && b.right() < 768.0 + crate::views::live::REACH + 20.0, "{a:?} {b:?}");
        st.volume_until = Some(std::time::Instant::now() + minute);
        assert_eq!((st.pill(), st.second()), (Pill::Volume, None));
    }
    #[test]
    fn the_dock_gets_wider_where_icons_are_pushed_aside() {
        let (ctx, mut st) = screen(1536.0, 864.0);
        st.tasks = (0..12).map(|i| rancor_core::tasks::Task { id: format!("{i}"), windows: vec![], pinned: false }).collect();
        let d = dock(&st, ctx);
        let full = (d.reach() * (d.growth - 1.0) / 2.0).round();
        assert_eq!(d.spread(d.w / 2.0), (full, full));
        // Beyond the middle of the first icon nothing moves any more.
        assert_eq!(d.spread(0.0), d.spread(DOCK_PAD + d.slot / 2.0));
        assert_eq!(d.spread(d.w), d.spread(d.w - DOCK_PAD - d.slot / 2.0));
        // The first icon grows by as much to its left as the glass does.
        let (left, grown) = (d.spread(DOCK_PAD + d.slot / 2.0).0, d.icon * (d.growth - 1.0) / 2.0);
        assert!((left - grown).abs() < 3.0, "{left} for {grown}");
    }
    #[test]
    fn a_dock_stands_on_any_edge() {
        let sh = shared();
        for side in [Edge::Bottom, Edge::Left, Edge::Right] {
            let (mut ctx, mut st) = screen(1536.0, 864.0);
            (st.cfg.bar.style, st.cfg.bar.side) = (rancor_core::config::Style::Mac, side);
            st.tasks = (0..9).map(|i| rancor_core::tasks::Task { id: format!("{i}"), windows: vec![], pinned: i < 4 }).collect();
            st.small = vec![5, 6];
            let p = islands(&st, &sh, &mut ctx, None).iter().find(|i| i.0 == Island::Apps).unwrap().1;
            let d = dock(&st, ctx);
            assert_eq!((p.w, p.h), d.size());
            let v = cells(&st, &d);
            // Start, 9 apps, a folder, 2 windows, the bin and 2 lines.
            assert_eq!(v.len(), 16);
            let last = v.last().unwrap();
            assert!((last.1 + d.slot + DOCK_PAD - d.w).abs() < 1.01, "{last:?} {d:?}");
            for (_, a) in &v {
                let i = d.icon(*a);
                assert!(i.x > 0.0 && i.y > 0.0 && i.right() < p.w + 0.01 && i.bottom() < p.h + 0.01, "{i:?} in {p:?}");
                // The dot is between the icon and the edge of the screen.
                let dot = d.dot(a + d.slot / 2.0, 4.0);
                assert!(!i.meets(&dot) && dot.x >= 0.0 && dot.y >= 0.0 && dot.right() <= p.w && dot.bottom() <= p.h, "{dot:?} {i:?}");
            }
            for (x, y) in [(p.x + 1.0, p.y + 1.0), (p.right() - 1.0, p.bottom() - 1.0)] {
                assert!(on_dock(&st, ctx, x, y) && !on_dock(&st, ctx, 700.0, 300.0));
                let m = at(&st, ctx, x, y, (200.0, 300.0));
                assert!(!m.meets(&p) && m.x >= 0.0 && m.y >= MENU_H && m.right() <= ctx.w && m.bottom() <= ctx.h, "{m:?} at {side:?}");
            }
            // The next window goes before the bin, where the last one has made room.
            let next = next_small(&st, ctx);
            st.small.push(7);
            let d = dock(&st, ctx);
            let at = cells(&st, &d).iter().find(|c| c.0 == Thing::Small(7)).unwrap().1;
            let now = dock_place(&d, ctx);
            assert_eq!(next, d.icon(at).offset(now.x, now.y));
            // What is lifted out of it leaves no gap.
            st.lifted = Some("win:7".into());
            assert_eq!(dock(&st, ctx).w, dock(&State { small: vec![5, 6], lifted: None, ..st }, ctx).w);
        }
    }
    #[test]
    fn a_grown_icon_keeps_its_feet_on_the_ground() {
        for side in [Edge::Bottom, Edge::Left, Edge::Right] {
            let (ctx, mut st) = screen(1536.0, 864.0);
            (st.cfg.bar.side, st.cfg.bar.growth) = (side, 1.5);
            let d = dock(&st, ctx);
            let i = d.icon(DOCK_PAD);
            let g = d.under(i, DOCK_PAD + d.slot / 2.0, 1.0);
            assert!((g.w - i.w * 1.5).abs() < 0.01);
            match side {
                Edge::Left => assert!((g.x - i.x).abs() < 0.01 && (g.cy() - i.cy()).abs() < 0.01),
                Edge::Right => assert!((g.right() - i.right()).abs() < 0.01 && (g.cy() - i.cy()).abs() < 0.01),
                _ => assert!((g.bottom() - i.bottom()).abs() < 0.01 && (g.cx() - i.cx()).abs() < 0.01),
            }
            assert_eq!(d.under(i, 40.0, 0.0), i);
        }
    }
    #[test]
    fn what_opens_from_the_dock_is_above_it() {
        let (ctx, mut st) = screen(1536.0, 864.0);
        st.cfg.bar.style = rancor_core::config::Style::Mac;
        let d = dock(&st, ctx);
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
