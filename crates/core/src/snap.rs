//! Taking a picture of a part of the screen: what is chosen, in whole pixels.
use crate::{rect, Rect};

type At = (f32, f32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Area,
    Window,
    Screen,
    /// Read what is written there.
    Text,
}
impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Area, Mode::Window, Mode::Screen, Mode::Text];
    pub fn next(self, back: bool) -> Mode {
        let i = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Self::ALL[(i + if back { 3 } else { 1 }) % 4]
    }
    /// A box is pulled open in it.
    pub fn pulls(self) -> bool {
        matches!(self, Mode::Area | Mode::Text)
    }
}

/// A box that is being pulled open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    from: At,
    to: At,
    /// Where the pointer was last.
    at: At,
}
impl Pull {
    pub fn new(at: At) -> Pull {
        Pull { from: at, to: at, at }
    }
    /// The pointer is there now. `carry`: all of the box comes along. `square`: with sides of the same length.
    pub fn go(&mut self, at: At, carry: bool, square: bool, screen: At) {
        let d = (at.0 - self.at.0, at.1 - self.at.1);
        self.at = at;
        if carry {
            let r = self.span();
            let dx = d.0.clamp(-r.x, (screen.0 - r.right()).max(-r.x));
            let dy = d.1.clamp(-r.y, (screen.1 - r.bottom()).max(-r.y));
            for p in [&mut self.from, &mut self.to] {
                *p = (p.0 + dx, p.1 + dy);
            }
            return;
        }
        self.to = if square { squared(self.from, at) } else { at };
    }
    fn span(&self) -> Rect {
        span(self.from, self.to)
    }
    /// Whole pixels, none outside the screen.
    pub fn rect(&self, screen: At) -> Rect {
        whole(self.span(), screen)
    }
}

pub fn span(a: At, b: At) -> Rect {
    rect(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}
/// `b` moved so that it makes a square with `a`.
pub fn squared(a: At, b: At) -> At {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.abs().max(dy.abs());
    (a.0 + n.copysign(dx), a.1 + n.copysign(dy))
}
pub fn whole(r: Rect, screen: At) -> Rect {
    let (x0, y0) = (r.x.round().clamp(0.0, screen.0), r.y.round().clamp(0.0, screen.1));
    let (x1, y1) = (r.right().round().clamp(0.0, screen.0), r.bottom().round().clamp(0.0, screen.1));
    rect(x0, y0, x1 - x0, y1 - y0)
}

/// The window at a place; they are given from the front to the back.
pub fn under(wins: &[(isize, Rect)], x: f32, y: f32) -> Option<usize> {
    wins.iter().position(|w| w.1.contains(x, y))
}
/// Nothing lies on this window, and all of it is on the screen.
pub fn free(wins: &[(isize, Rect)], i: usize, screen: At) -> bool {
    let r = wins[i].1;
    let apart = |o: &Rect| o.right() <= r.x || o.x >= r.right() || o.bottom() <= r.y || o.y >= r.bottom();
    r.x >= 0.0 && r.y >= 0.0 && r.right() <= screen.0 && r.bottom() <= screen.1 && wins[..i].iter().all(|w| apart(&w.1))
}

/// A place for the size beside the pointer, where it does not leave the screen.
pub fn beside(at: At, size: At, screen: At, gap: f32) -> At {
    let one = |p: f32, s: f32, all: f32| if p + gap + s > all - 4.0 { p - gap - s } else { p + gap };
    (one(at.0, size.0, screen.0).max(0.0), one(at.1, size.1, screen.1).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: At = (1000.0, 600.0);

    #[test]
    fn a_box_opens_in_every_direction() {
        let mut p = Pull::new((500.0, 300.0));
        p.go((420.4, 250.6), false, false, S);
        assert_eq!(p.rect(S), rect(420.0, 251.0, 80.0, 49.0));
        p.go((2000.0, -50.0), false, false, S);
        assert_eq!(p.rect(S), rect(500.0, 0.0, 500.0, 300.0));
        p.go((560.0, 280.0), false, true, S);
        assert_eq!(p.rect(S), rect(500.0, 240.0, 60.0, 60.0));
    }
    #[test]
    fn it_can_be_carried_and_opened_further() {
        let mut p = Pull::new((100.0, 100.0));
        p.go((200.0, 150.0), false, false, S);
        p.go((230.0, 170.0), true, false, S);
        assert_eq!(p.rect(S), rect(130.0, 120.0, 100.0, 50.0));
        // Not over the edge.
        p.go((-900.0, 170.0), true, false, S);
        assert_eq!(p.rect(S), rect(0.0, 120.0, 100.0, 50.0));
        p.go((150.0, 200.0), false, false, S);
        assert_eq!(p.rect(S), rect(0.0, 120.0, 150.0, 80.0));
    }
    #[test]
    fn windows_from_the_front() {
        let w = [(1, rect(10.0, 10.0, 100.0, 100.0)), (2, rect(50.0, 50.0, 200.0, 200.0)), (3, rect(400.0, 0.0, 100.0, 100.0)), (4, rect(950.0, 0.0, 100.0, 50.0))];
        assert_eq!(under(&w, 60.0, 60.0), Some(0));
        assert_eq!(under(&w, 120.0, 60.0), Some(1));
        assert_eq!(under(&w, 700.0, 500.0), None);
        assert_eq!([0, 1, 2, 3].map(|i| free(&w, i, S)), [true, false, true, false]);
    }
    #[test]
    fn the_size_stays_on_the_screen() {
        assert_eq!(beside((10.0, 10.0), (80.0, 20.0), S, 14.0), (24.0, 24.0));
        assert_eq!(beside((990.0, 590.0), (80.0, 20.0), S, 14.0), (896.0, 556.0));
    }
    #[test]
    fn modes_go_round() {
        assert_eq!(Mode::Text.next(false), Mode::Area);
        assert_eq!(Mode::Area.next(true), Mode::Text);
    }
}
