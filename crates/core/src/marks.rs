//! What is drawn on a picture: marks that can still be moved, changed and taken back, and the part
//! of the picture that stays. Everything is in pixels of the picture.
use crate::snap::{span, squared, whole};
use crate::{rect, Rect};

pub type At = (f32, f32);

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Pen(Vec<At>),
    /// Wide, and what is below can still be read.
    Marker(Vec<At>),
    Arrow(At, At),
    Line(At, At),
    Box(At, At),
    Oval(At, At),
    /// Where it begins, what it says, and how large that is.
    Text(At, String, At),
    /// Nobody can read what is there.
    Hide(At, At),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub shape: Shape,
    /// Which of the colours.
    pub color: usize,
    pub width: f32,
}

fn near((x, y): At, a: At, b: At) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx * dx + dy * dy;
    let t = if n > 0.0 { (((x - a.0) * dx + (y - a.1) * dy) / n).clamp(0.0, 1.0) } else { 0.0 };
    (x - a.0 - dx * t).hypot(y - a.1 - dy * t)
}
/// `b` moved so that the line from `a` is level, upright or halfway between.
pub fn straight(a: At, b: At) -> At {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let step = std::f32::consts::FRAC_PI_4;
    let (s, c) = ((dy.atan2(dx) / step).round() * step).sin_cos();
    let n = dx * c + dy * s;
    (a.0 + n * c, a.1 + n * s)
}
/// Where the shaft of an arrow ends, and the corners of its head.
pub fn head(a: At, b: At, width: f32) -> (At, [At; 3]) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy).max(0.01);
    let (ux, uy) = (dx / len, dy / len);
    let deep = (width * 4.6).min(len * 0.8);
    let half = deep * 0.46;
    let foot = (b.0 - ux * deep, b.1 - uy * deep);
    let shaft = (b.0 - ux * deep * 0.8, b.1 - uy * deep * 0.8);
    (shaft, [b, (foot.0 - uy * half, foot.1 + ux * half), (foot.0 + uy * half, foot.1 - ux * half)])
}

impl Mark {
    /// Everything it covers.
    pub fn bounds(&self) -> Rect {
        let w = self.width;
        match &self.shape {
            Shape::Pen(v) | Shape::Marker(v) => {
                let on = |f: fn(f32, f32) -> f32, i: f32, k: fn(&At) -> f32| v.iter().map(k).fold(i, f);
                let (x0, x1) = (on(f32::min, f32::MAX, |p| p.0), on(f32::max, f32::MIN, |p| p.0));
                let (y0, y1) = (on(f32::min, f32::MAX, |p| p.1), on(f32::max, f32::MIN, |p| p.1));
                rect(x0, y0, x1 - x0, y1 - y0).inset(-w, -w)
            }
            Shape::Arrow(a, b) => span(*a, *b).inset(-w * 3.0, -w * 3.0),
            Shape::Line(a, b) | Shape::Box(a, b) | Shape::Oval(a, b) => span(*a, *b).inset(-w, -w),
            Shape::Hide(a, b) => span(*a, *b),
            Shape::Text(a, _, s) => rect(a.0, a.1, s.0, s.1),
        }
    }
    /// There is nothing of it to be seen.
    pub fn empty(&self) -> bool {
        match &self.shape {
            Shape::Pen(v) | Shape::Marker(v) => v.is_empty(),
            Shape::Arrow(a, b) | Shape::Line(a, b) => (a.0 - b.0).hypot(a.1 - b.1) < 2.0,
            Shape::Box(a, b) | Shape::Oval(a, b) | Shape::Hide(a, b) => (a.0 - b.0).abs() < 2.0 || (a.1 - b.1).abs() < 2.0,
            Shape::Text(_, t, _) => t.trim().is_empty(),
        }
    }
    /// Whether `p` is on what is painted; `inside` counts what a box or a ring has in it as well.
    fn hit(&self, p: At, reach: f32, inside: bool) -> bool {
        let r = self.width / 2.0 + reach;
        match &self.shape {
            Shape::Pen(v) | Shape::Marker(v) => v.windows(2).any(|w| near(p, w[0], w[1]) <= r) || v.first().is_some_and(|a| near(p, *a, *a) <= r),
            Shape::Arrow(a, b) | Shape::Line(a, b) => near(p, *a, *b) <= r + if matches!(self.shape, Shape::Arrow(..)) { self.width } else { 0.0 },
            Shape::Box(a, b) => {
                let s = span(*a, *b);
                s.inset(-r, -r).contains(p.0, p.1) && (inside || !s.inset(r.min(s.w / 2.0), r.min(s.h / 2.0)).contains(p.0, p.1))
            }
            Shape::Oval(a, b) => {
                let s = span(*a, *b);
                // How far out, where 1 is on the line.
                let d = ((p.0 - s.cx()) / (s.w / 2.0).max(1.0)).hypot((p.1 - s.cy()) / (s.h / 2.0).max(1.0));
                let far = r / (s.w.min(s.h) / 2.0).max(1.0);
                d <= 1.0 + far && (inside || d >= 1.0 - far)
            }
            Shape::Text(..) | Shape::Hide(..) => self.bounds().inset(-reach, -reach).contains(p.0, p.1),
        }
    }
    pub fn shift(&mut self, d: At) {
        let go = |p: &mut At| *p = (p.0 + d.0, p.1 + d.1);
        match &mut self.shape {
            Shape::Pen(v) | Shape::Marker(v) => v.iter_mut().for_each(go),
            Shape::Arrow(a, b) | Shape::Line(a, b) | Shape::Box(a, b) | Shape::Oval(a, b) | Shape::Hide(a, b) => [a, b].into_iter().for_each(go),
            Shape::Text(a, ..) => go(a),
        }
    }
    /// Where it can be taken to give it another shape.
    pub fn grips(&self) -> Vec<At> {
        match &self.shape {
            Shape::Arrow(a, b) | Shape::Line(a, b) => vec![*a, *b],
            Shape::Box(a, b) | Shape::Oval(a, b) | Shape::Hide(a, b) => vec![*a, (b.0, a.1), *b, (a.0, b.1)],
            _ => vec![],
        }
    }
    /// One of its grips is there now.
    pub fn pull(&mut self, grip: usize, to: At, even: bool) {
        match &mut self.shape {
            Shape::Arrow(a, b) | Shape::Line(a, b) => {
                let (this, other) = if grip == 0 { (a, *b) } else { (b, *a) };
                *this = if even { straight(other, to) } else { to };
            }
            Shape::Box(a, b) | Shape::Oval(a, b) | Shape::Hide(a, b) => {
                let left = matches!(grip, 0 | 3);
                let top = matches!(grip, 0 | 1);
                let far = (if left { b.0 } else { a.0 }, if top { b.1 } else { a.1 });
                let to = if even { squared(far, to) } else { to };
                *(if left { &mut a.0 } else { &mut b.0 }) = to.0;
                *(if top { &mut a.1 } else { &mut b.1 }) = to.1;
            }
            _ => {}
        }
    }
    /// The pointer draws on.
    pub fn draw(&mut self, to: At, even: bool) {
        match &mut self.shape {
            Shape::Pen(v) | Shape::Marker(v) => {
                if even && !v.is_empty() {
                    v.truncate(1);
                    v.push(straight(v[0], to));
                } else if v.last().is_none_or(|l| (l.0 - to.0).hypot(l.1 - to.1) >= 1.5) {
                    v.push(to);
                }
            }
            Shape::Text(..) => {}
            _ => self.pull(if matches!(self.shape, Shape::Arrow(..) | Shape::Line(..)) { 1 } else { 2 }, to, even),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    marks: Vec<Mark>,
    crop: Option<Rect>,
}
/// All of it, with what it was before.
#[derive(Debug, Default)]
pub struct Sheet {
    pub size: At,
    now: State,
    past: Vec<State>,
    future: Vec<State>,
    /// As it was put away last.
    kept: State,
}
impl Sheet {
    pub fn new(size: At) -> Sheet {
        Sheet { size, ..Default::default() }
    }
    pub fn marks(&self) -> &[Mark] {
        &self.now.marks
    }
    pub fn all(&self) -> Rect {
        rect(0.0, 0.0, self.size.0, self.size.1)
    }
    /// What stays of the picture.
    pub fn view(&self) -> Rect {
        self.now.crop.unwrap_or(self.all())
    }
    /// Whatever comes next can be taken back.
    pub fn note(&mut self) {
        self.past.push(self.now.clone());
        self.future.clear();
    }
    /// Take the last note back if nothing has come of it.
    pub fn settle(&mut self) {
        if self.past.last() == Some(&self.now) {
            self.past.pop();
        }
    }
    pub fn add(&mut self, m: Mark) -> usize {
        self.note();
        self.now.marks.push(m);
        self.now.marks.len() - 1
    }
    /// Change one without a note.
    pub fn mark(&mut self, i: usize) -> Option<&mut Mark> {
        self.now.marks.get_mut(i)
    }
    /// Remove one without a note.
    pub fn take(&mut self, i: usize) {
        if i < self.now.marks.len() {
            self.now.marks.remove(i);
        }
    }
    pub fn remove(&mut self, i: usize) {
        if i < self.now.marks.len() {
            self.note();
            self.now.marks.remove(i);
        }
    }
    /// Keep only this part; all of it is as good as none.
    pub fn cut(&mut self, r: Rect) {
        let r = whole(r, self.size);
        let r = Some(r).filter(|r| *r != self.all() && r.w >= 1.0 && r.h >= 1.0);
        if r != self.now.crop {
            self.note();
            self.now.crop = r;
        }
    }
    pub fn undo(&mut self) -> bool {
        let Some(s) = self.past.pop() else { return false };
        self.future.push(std::mem::replace(&mut self.now, s));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(s) = self.future.pop() else { return false };
        self.past.push(std::mem::replace(&mut self.now, s));
        true
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.past.is_empty(), !self.future.is_empty())
    }
    pub fn changed(&self) -> bool {
        self.now != self.kept
    }
    /// It is somewhere now, so nothing would be lost.
    pub fn keep(&mut self) {
        self.kept = self.now.clone();
    }
    pub fn plain(&self) -> bool {
        self.now == State::default()
    }
    /// The one at this place: the uppermost, and what is painted before what is only around it.
    pub fn hit(&self, p: At, reach: f32) -> Option<usize> {
        [false, true].into_iter().find_map(|inside| self.now.marks.iter().rposition(|m| m.hit(p, reach, inside)))
    }
}

/// Which edges of a box follow the pointer: −1 is left or upper, 1 right or lower. `(0, 0)` moves all of it.
pub type Edges = (i8, i8);
pub fn edges(r: Rect, p: At, reach: f32) -> Option<Edges> {
    let one = |v: f32, lo: f32, hi: f32| match () {
        // In a small box the nearer one wins.
        _ if (v - lo).abs() <= reach && (v - lo).abs() <= (v - hi).abs() => Some(-1),
        _ if (v - hi).abs() <= reach => Some(1),
        _ if v > lo && v < hi => Some(0),
        _ => None,
    };
    Some((one(p.0, r.x, r.right())?, one(p.1, r.y, r.bottom())?))
}
/// The box after its edges were pulled by `d`, inside `size` and never smaller than `least`.
pub fn pulled(r: Rect, e: Edges, d: At, size: At, least: f32) -> Rect {
    let one = |lo: f32, hi: f32, e: i8, d: f32, all: f32| match e {
        -1 => ((lo + d).clamp(0.0, (hi - least).max(0.0)), hi),
        1 => (lo, (hi + d).clamp((lo + least).min(all), all)),
        _ => (lo, hi),
    };
    if e == (0, 0) {
        return rect((r.x + d.0).clamp(0.0, (size.0 - r.w).max(0.0)), (r.y + d.1).clamp(0.0, (size.1 - r.h).max(0.0)), r.w, r.h);
    }
    let ((x0, x1), (y0, y1)) = (one(r.x, r.right(), e.0, d.0, size.0), one(r.y, r.bottom(), e.1, d.1, size.1));
    rect(x0, y0, x1 - x0, y1 - y0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mark(shape: Shape) -> Mark {
        Mark { shape, color: 0, width: 4.0 }
    }

    #[test]
    fn everything_can_be_taken_back() {
        let mut s = Sheet::new((400.0, 300.0));
        assert!(s.plain() && !s.changed() && s.can() == (false, false));
        let i = s.add(mark(Shape::Box((10.0, 10.0), (90.0, 60.0))));
        s.add(mark(Shape::Line((0.0, 0.0), (50.0, 0.0))));
        s.cut(rect(5.0, 5.0, 200.0, 100.0));
        assert_eq!(s.view(), rect(5.0, 5.0, 200.0, 100.0));
        s.undo();
        s.undo();
        assert_eq!((s.marks().len(), s.view(), s.can()), (1, s.all(), (true, true)));
        s.redo();
        assert_eq!(s.marks().len(), 2);
        s.keep();
        assert!(!s.changed());
        s.remove(i);
        assert!(s.changed() && s.can() == (true, false));
        s.undo();
        // Back to what was put away, so there is nothing to lose.
        assert!(!s.changed());
    }
    #[test]
    fn a_note_without_a_change_is_none() {
        let mut s = Sheet::new((400.0, 300.0));
        s.note();
        s.settle();
        assert_eq!(s.can(), (false, false));
        s.cut(s.all());
        assert_eq!(s.can(), (false, false));
        s.add(mark(Shape::Text((0.0, 0.0), "a".into(), (9.0, 9.0))));
        s.note();
        s.mark(0).unwrap().shift((3.0, 0.0));
        s.settle();
        s.undo();
        assert_eq!(s.marks()[0].bounds().x, 0.0);
        // Begun and given up.
        let i = s.add(mark(Shape::Pen(vec![])));
        s.take(i);
        s.settle();
        assert_eq!((s.marks().len(), s.can().0), (1, true));
    }
    #[test]
    fn the_uppermost_line_before_what_is_around_it() {
        let mut s = Sheet::new((400.0, 300.0));
        s.add(mark(Shape::Line((50.0, 50.0), (80.0, 50.0))));
        s.add(mark(Shape::Box((10.0, 10.0), (200.0, 200.0))));
        s.add(mark(Shape::Oval((10.0, 210.0), (110.0, 290.0))));
        assert_eq!(s.hit((60.0, 51.0), 3.0), Some(0));
        assert_eq!(s.hit((10.0, 100.0), 3.0), Some(1));
        assert_eq!(s.hit((120.0, 120.0), 3.0), Some(1));
        assert_eq!(s.hit((60.0, 211.0), 3.0), Some(2));
        assert_eq!(s.hit((60.0, 250.0), 3.0), Some(2));
        assert_eq!(s.hit((390.0, 10.0), 3.0), None);
    }
    #[test]
    fn corners_can_be_pulled_through_each_other() {
        let mut m = mark(Shape::Box((10.0, 10.0), (50.0, 50.0)));
        m.pull(1, (70.0, 0.0), false);
        assert_eq!(m.shape, Shape::Box((10.0, 0.0), (70.0, 50.0)));
        m.pull(0, (90.0, 80.0), false);
        assert_eq!(m.shape, Shape::Box((90.0, 80.0), (70.0, 50.0)));
        let mut m = mark(Shape::Arrow((0.0, 0.0), (10.0, 0.0)));
        m.draw((100.0, 8.0), true);
        let Shape::Arrow(_, b) = m.shape else { panic!() };
        assert!((b.0 - 100.0).abs() < 0.01 && b.1.abs() < 0.01);
    }
    #[test]
    fn a_pen_keeps_only_what_moves() {
        let mut m = mark(Shape::Pen(vec![(0.0, 0.0)]));
        for x in 0..20 {
            m.draw((x as f32 * 0.5, 0.0), false);
        }
        let Shape::Pen(v) = &m.shape else { panic!() };
        assert!(v.len() < 9);
        assert_eq!(m.bounds(), rect(-4.0, -4.0, v.last().unwrap().0 + 8.0, 8.0));
        m.draw((40.0, 39.0), true);
        let Shape::Pen(v) = &m.shape else { panic!() };
        assert!(v.len() == 2 && (v[1].0 - v[1].1).abs() < 0.01);
    }
    #[test]
    fn an_arrow_points_at_its_end() {
        let (shaft, [tip, l, r]) = head((0.0, 0.0), (100.0, 0.0), 4.0);
        assert_eq!(tip, (100.0, 0.0));
        assert!(shaft.0 > l.0 && l.0 == r.0 && l.1 == -r.1 && l.1 > 4.0);
        // A short one is nearly all head.
        let (_, [_, l, _]) = head((0.0, 0.0), (10.0, 0.0), 4.0);
        assert!((l.0 - 2.0).abs() < 0.01);
    }
    #[test]
    fn a_part_is_cut_out() {
        let r = rect(100.0, 100.0, 200.0, 100.0);
        let size = (400.0, 300.0);
        assert_eq!(edges(r, (102.0, 98.0), 8.0), Some((-1, -1)));
        assert_eq!(edges(r, (200.0, 203.0), 8.0), Some((0, 1)));
        assert_eq!(edges(r, (200.0, 150.0), 8.0), Some((0, 0)));
        assert_eq!(edges(r, (50.0, 150.0), 8.0), None);
        assert_eq!(pulled(r, (-1, 0), (-500.0, 9.0), size, 16.0), rect(0.0, 100.0, 300.0, 100.0));
        assert_eq!(pulled(r, (-1, 1), (500.0, -500.0), size, 16.0), rect(284.0, 100.0, 16.0, 16.0));
        assert_eq!(pulled(r, (0, 0), (500.0, -500.0), size, 16.0), rect(200.0, 0.0, 200.0, 100.0));
    }
}
