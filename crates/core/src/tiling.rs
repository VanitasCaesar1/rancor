//! Windows next to each other: which part of the screen a window gets, by dragging it to an edge or with the arrow keys.
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};

/// A part of a screen that is twelve wide and twelve high, so that halves, thirds and quarters are all whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Zone {
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
}
const fn zone(x: u8, y: u8, w: u8, h: u8) -> Zone {
    Zone { x, y, w, h }
}
pub const LEFT: Zone = zone(0, 0, 6, 12);
pub const RIGHT: Zone = zone(6, 0, 6, 12);
pub const TOP: Zone = zone(0, 0, 12, 6);
pub const BOTTOM: Zone = zone(0, 6, 12, 6);
pub const THIRDS: [Zone; 3] = [zone(0, 0, 4, 12), zone(4, 0, 4, 12), zone(8, 0, 4, 12)];
pub const ALL: Zone = zone(0, 0, 12, 12);
const LEFT_WIDE: Zone = zone(0, 0, 8, 12);
const RIGHT_WIDE: Zone = zone(4, 0, 8, 12);

impl Zone {
    /// Where that is, with the same gap between two windows as between a window and the edge.
    pub fn place(self, work: Rect, gap: f32) -> Rect {
        let at = |from: f32, all: f32, n: u8| from + gap / 2.0 + (all - gap) * n as f32 / 12.0;
        let (x0, x1) = (at(work.x, work.w, self.x), at(work.x, work.w, self.x + self.w));
        let (y0, y1) = (at(work.y, work.h, self.y), at(work.y, work.h, self.y + self.h));
        let (l, t) = ((x0 + gap / 2.0).round(), (y0 + gap / 2.0).round());
        rect(l, t, (x1 - gap / 2.0).round() - l, (y1 - gap / 2.0).round() - t)
    }
    /// Which of them a window is in, if any.
    pub fn of(r: Rect, work: Rect, gap: f32) -> Option<Zone> {
        const OFF: f32 = 6.0;
        all().find(|z| {
            let q = z.place(work, gap);
            // Some cannot be made as narrow or as low as that, but they begin where they should.
            let near = |a: f32, b: f32| (a - b).abs() <= OFF;
            near(q.y, r.y) && near(q.h, r.h) && near(q.w, r.w) && near(q.x, r.x)
        })
    }
    /// The same place on the other side.
    pub fn mirrored(self) -> Zone {
        Zone { x: 12 - self.x - self.w, ..self }
    }
}
fn all() -> impl Iterator<Item = Zone> {
    let wide = [(0, 6), (6, 6), (0, 4), (4, 4), (8, 4), (0, 8), (4, 8), (0, 12)];
    wide.into_iter().flat_map(|(x, w)| [(0, 12), (0, 6), (6, 6)].map(|(y, h)| zone(x, y, w, h)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Zone(Zone),
    /// As large as the screen allows, the way Windows does it.
    Max,
    /// As it was before all this.
    Back,
    Away,
}

/// The pointer has pulled a window to an edge of the screen. `reach`: how near counts.
pub fn at_edge(x: f32, y: f32, screen: Rect, reach: f32) -> Option<To> {
    let (dx, dy) = ((x - screen.x) / screen.w, (y - screen.y) / screen.h);
    let (l, r, t, b) = (x - screen.x < reach, screen.right() - 1.0 - x < reach, y - screen.y < reach, screen.bottom() - 1.0 - y < reach);
    const CORNER: f32 = 0.2;
    let side = |left: bool| if left { LEFT } else { RIGHT };
    let half = |left: bool, upper: bool| To::Zone(Zone { y: if upper { 0 } else { 6 }, h: 6, ..side(left) });
    match () {
        _ if l || r => Some(match () {
            _ if dy < CORNER => half(l, true),
            _ if dy > 1.0 - CORNER => half(l, false),
            _ => To::Zone(side(l)),
        }),
        _ if t && dx < CORNER / 2.0 => Some(half(true, true)),
        _ if t && dx > 1.0 - CORNER / 2.0 => Some(half(false, true)),
        _ if t => Some(To::Max),
        _ if b => Some(To::Zone(THIRDS[((dx * 3.0) as usize).min(2)])),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}
/// What an arrow key does with a window that is there now. The same key again goes on: half, third, two thirds.
pub fn step(now: Option<Zone>, max: bool, way: Way) -> To {
    if max {
        return match way {
            Way::Left => To::Zone(LEFT),
            Way::Right => To::Zone(RIGHT),
            Way::Up => To::Zone(TOP),
            Way::Down => To::Back,
        };
    }
    let Some(z) = now else {
        return match way {
            Way::Left => To::Zone(LEFT),
            Way::Right => To::Zone(RIGHT),
            Way::Up => To::Max,
            Way::Down => To::Away,
        };
    };
    let full = z.h == 12;
    match way {
        Way::Left | Way::Right => {
            // Seen from the left, whichever side it is.
            let left = way == Way::Left;
            let s = if left { z } else { z.mirrored() };
            let next = match (s.x, s.w) {
                (0, 6) => THIRDS[0],
                (0, 4) => LEFT_WIDE,
                _ => LEFT,
            };
            let next = Zone { y: z.y, h: z.h, ..next };
            To::Zone(if left { next } else { next.mirrored() })
        }
        Way::Up if full => To::Zone(Zone { y: 0, h: 6, ..z }),
        Way::Up if z.y == 0 => To::Max,
        Way::Down if full => To::Zone(Zone { y: 6, h: 6, ..z }),
        Way::Down if z.y == 6 => To::Back,
        Way::Up | Way::Down => To::Zone(Zone { y: 0, h: 12, ..z }),
    }
}
/// What is left of the screen next to a window, for the other one.
pub fn rest(z: Zone) -> Option<Zone> {
    match z {
        LEFT => Some(RIGHT),
        RIGHT => Some(LEFT),
        _ if z == THIRDS[0] => Some(RIGHT_WIDE),
        _ if z == THIRDS[2] => Some(LEFT_WIDE),
        LEFT_WIDE => Some(THIRDS[2]),
        RIGHT_WIDE => Some(THIRDS[0]),
        TOP => Some(BOTTOM),
        BOTTOM => Some(TOP),
        _ => None,
    }
}

/// One window of an arrangement that is kept under a name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seat {
    pub app: String,
    /// The place in parts of the screen's free area: left, top, width, height, 0–1.
    pub at: [f32; 4],
    pub max: bool,
    /// Which screen, counted from the left.
    pub screen: usize,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrangement {
    pub name: String,
    pub seats: Vec<Seat>,
}
/// Which open window goes to which seat: the front one of an app to its first seat. `None`: it has to be opened.
pub fn seat<'a>(seats: &[Seat], open: impl Iterator<Item = (isize, &'a str)>) -> Vec<Option<isize>> {
    let mut open: Vec<(isize, &str)> = open.collect();
    seats
        .iter()
        .map(|s| {
            let i = open.iter().position(|o| o.1 == s.app)?;
            Some(open.remove(i).0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: Rect = rect(100.0, 0.0, 1920.0, 1080.0);
    const WORK: Rect = rect(100.0, 32.0, 1920.0, 960.0);

    #[test]
    fn places_meet_with_one_gap() {
        for gap in [0.0, 8.0, 13.0] {
            let (l, r) = (LEFT.place(WORK, gap), RIGHT.place(WORK, gap));
            assert!((r.x - l.right() - gap).abs() <= 1.0 && (l.x - WORK.x - gap).abs() <= 1.0 && (WORK.right() - r.right() - gap).abs() <= 1.0);
            assert!((WORK.bottom() - l.bottom() - gap).abs() <= 1.0);
            for z in all() {
                assert_eq!(Zone::of(z.place(WORK, gap), WORK, gap), Some(z));
            }
        }
        assert_eq!(Zone::of(rect(300.0, 200.0, 800.0, 600.0), WORK, 8.0), None);
    }
    #[test]
    fn edges() {
        let at = |x, y| at_edge(x, y, SCREEN, 4.0);
        assert_eq!(at(101.0, 500.0), Some(To::Zone(LEFT)));
        assert_eq!(at(2019.0, 500.0), Some(To::Zone(RIGHT)));
        assert_eq!(at(1000.0, 0.0), Some(To::Max));
        assert_eq!(at(100.0, 10.0), Some(To::Zone(zone(0, 0, 6, 6))));
        assert_eq!(at(2019.0, 1079.0), Some(To::Zone(zone(6, 6, 6, 6))));
        assert_eq!(at(1000.0, 1079.0), Some(To::Zone(THIRDS[1])));
        assert_eq!(at(1000.0, 500.0), None);
    }
    #[test]
    fn keys_go_round() {
        let mut z = None;
        let mut seen = vec![];
        for _ in 0..4 {
            let To::Zone(n) = step(z, false, Way::Right) else { panic!() };
            seen.push(n);
            z = Some(n);
        }
        assert_eq!(seen, [RIGHT, THIRDS[2], RIGHT_WIDE, RIGHT]);
        // To the other side from anywhere, and it keeps its height.
        assert_eq!(step(Some(zone(6, 6, 6, 6)), false, Way::Left), To::Zone(zone(0, 6, 6, 6)));
        assert_eq!(step(Some(LEFT), false, Way::Up), To::Zone(zone(0, 0, 6, 6)));
        assert_eq!(step(Some(zone(0, 0, 6, 6)), false, Way::Up), To::Max);
        assert_eq!(step(Some(zone(0, 0, 6, 6)), false, Way::Down), To::Zone(LEFT));
        assert_eq!(step(Some(zone(0, 6, 6, 6)), false, Way::Down), To::Back);
        assert_eq!((step(None, true, Way::Down), step(None, false, Way::Down)), (To::Back, To::Away));
    }
    #[test]
    fn whatever_is_pressed_there_is_an_answer() {
        for z in all().map(Some).chain([None]) {
            for w in [Way::Left, Way::Right, Way::Up, Way::Down] {
                if let To::Zone(n) = step(z, false, w) {
                    assert!(n.x + n.w <= 12 && n.y + n.h <= 12 && Some(n) != z, "{z:?} {w:?}");
                }
            }
            if let Some(r) = z.and_then(rest) {
                assert_eq!(r.w as u32 * r.h as u32 + z.unwrap().w as u32 * z.unwrap().h as u32, 144);
            }
        }
    }
    #[test]
    fn seats() {
        let s = |a: &str| Seat { app: a.into(), ..Default::default() };
        let v = seat(&[s("mail"), s("web"), s("web"), s("notes")], [(1, "web"), (2, "mail"), (3, "web"), (4, "web")].into_iter());
        assert_eq!(v, [Some(2), Some(1), Some(3), None]);
    }
}
