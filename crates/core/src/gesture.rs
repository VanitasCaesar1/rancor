//! Several fingers on a touchpad: what they mean. Everything is in millimetres, so it feels the same on every pad.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Finger {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Up,
    Down,
    Left,
    Right,
    /// Four fingers or more come together, or go apart.
    Pinch,
    Spread,
}

/// This far they have to go, and this far again for the next one of the same kind.
const GO: f32 = 11.0;
const NEXT: f32 = 26.0;

#[derive(Debug, Default)]
pub struct Hand {
    fingers: Vec<Finger>,
    /// How far they have gone together since they came down, or since the last sign.
    way: (f32, f32),
    /// How much wider or narrower they are than at first.
    first: Option<f32>,
    done: Option<Sign>,
}
fn spread(f: &[Finger]) -> f32 {
    let n = f.len() as f32;
    let (x, y) = (f.iter().map(|f| f.x).sum::<f32>() / n, f.iter().map(|f| f.y).sum::<f32>() / n);
    f.iter().map(|f| (f.x - x).hypot(f.y - y)).sum::<f32>() / n
}
impl Hand {
    /// All fingers that touch the pad now.
    pub fn frame(&mut self, now: &[Finger]) -> Option<Sign> {
        if now.len() < 3 {
            // One finger may leave a little before the others; only a hand that is gone begins anew.
            if now.is_empty() {
                *self = Hand::default();
            } else {
                self.fingers.clear();
            }
            return None;
        }
        // Only those that were there before say how far it went: one that is new, or gone, moves nothing.
        let same: Vec<(Finger, Finger)> = now.iter().filter_map(|f| self.fingers.iter().find(|o| o.id == f.id).map(|o| (*o, *f))).collect();
        let settled = now.len() == self.fingers.len() && same.len() == now.len();
        self.fingers = now.to_vec();
        if !settled {
            self.first = None;
        }
        if same.len() < 3 {
            return None;
        }
        let n = same.len() as f32;
        self.way.0 += same.iter().map(|(a, b)| b.x - a.x).sum::<f32>() / n;
        self.way.1 += same.iter().map(|(a, b)| b.y - a.y).sum::<f32>() / n;
        let (x, y) = self.way;

        if now.len() >= 4 && self.done.is_none() {
            let wide = spread(now);
            let first = *self.first.get_or_insert(wide);
            let by = wide - first;
            // More than the hand as a whole has moved.
            if by.abs() > (first * 0.25).max(5.0) && by.abs() > x.hypot(y) * 0.7 {
                self.done = Some(if by < 0.0 { Sign::Pinch } else { Sign::Spread });
                return self.done;
            }
        }
        let sign = match () {
            _ if x.abs() > y.abs() * 1.4 => {
                if x < 0.0 {
                    Sign::Left
                } else {
                    Sign::Right
                }
            }
            _ if y.abs() > x.abs() * 1.4 => {
                if y < 0.0 {
                    Sign::Up
                } else {
                    Sign::Down
                }
            }
            _ => return None,
        };
        let far = x.abs().max(y.abs());
        let next = match self.done {
            None => far > GO,
            // Back again, or once more to the same side. Never from one kind to another without letting go.
            Some(d) => matches!((d, sign), (Sign::Left | Sign::Right, Sign::Left | Sign::Right) | (Sign::Up, Sign::Down) | (Sign::Down, Sign::Up)) && far > if d == sign { NEXT } else { GO * 1.5 },
        };
        if next {
            (self.done, self.way) = (Some(sign), (0.0, 0.0));
            return Some(sign);
        }
        if self.done == Some(sign) && far > NEXT {
            // Further up or down says nothing new, but the way back begins where they are.
            self.way = (0.0, 0.0);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hand(n: u32, x: f32, y: f32, k: f32) -> Vec<Finger> {
        (0..n).map(|i| Finger { id: i, x: x + (i as f32 - (n - 1) as f32 / 2.0) * 15.0 * k, y: y + (i % 2) as f32 * 6.0 * k }).collect()
    }
    fn swipe(n: u32, by: (f32, f32)) -> Vec<Sign> {
        let mut h = Hand::default();
        (0..=40).filter_map(|i| h.frame(&hand(n, 50.0 + by.0 * i as f32 / 40.0, 30.0 + by.1 * i as f32 / 40.0, 1.0))).collect()
    }
    #[test]
    fn swipes() {
        assert_eq!(swipe(3, (0.0, -20.0)), [Sign::Up]);
        assert_eq!(swipe(4, (2.0, 20.0)), [Sign::Down]);
        assert_eq!(swipe(3, (-20.0, 3.0)), [Sign::Left]);
        assert_eq!(swipe(3, (60.0, 0.0)), [Sign::Right, Sign::Right]);
        // Up is said once, however far.
        assert_eq!(swipe(3, (0.0, -60.0)), [Sign::Up]);
    }
    #[test]
    fn two_fingers_scroll_and_a_slip_is_nothing() {
        assert!(swipe(2, (0.0, -40.0)).is_empty() && swipe(1, (40.0, 0.0)).is_empty() && swipe(3, (4.0, -5.0)).is_empty() && swipe(3, (15.0, -15.0)).is_empty());
    }
    #[test]
    fn pinches() {
        for (to, want) in [(0.5, Sign::Pinch), (1.6, Sign::Spread)] {
            let mut h = Hand::default();
            let v: Vec<_> = (0..=30).filter_map(|i| h.frame(&hand(4, 50.0, 30.0, 1.0 + (to - 1.0) * i as f32 / 30.0))).collect();
            assert_eq!(v, [want]);
        }
    }
    #[test]
    fn fingers_that_come_and_go_move_nothing() {
        let mut h = Hand::default();
        let far = |i: u32| Finger { id: 9 + i, x: 90.0, y: 5.0 };
        for i in 0..30 {
            let mut f = hand(3, 50.0, 30.0, 1.0);
            if i % 2 == 0 {
                f.push(far(i));
            }
            assert_eq!(h.frame(&f), None);
        }
    }
    #[test]
    fn there_and_back() {
        let mut h = Hand::default();
        let v: Vec<_> = (0..=40).chain((0..40).rev()).filter_map(|i| h.frame(&hand(3, 50.0, 40.0 - i as f32, 1.0))).collect();
        assert_eq!(v, [Sign::Up, Sign::Down]);
        assert_eq!(h.frame(&[]), None);
        assert_eq!(h.done, None);
    }
}
