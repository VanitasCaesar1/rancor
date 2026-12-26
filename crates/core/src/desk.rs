//! The desktop: where each icon has its place, and how things of a kind lie in one stack.
//! Places are counted from the corner where the icons begin, so that they stay with it on another screen.
use crate::i18n::tr;
use crate::listing::{Item, Kind, Step};
use crate::{rect, Rect};
use std::collections::{BTreeMap, HashSet};

/// Column and row.
pub type Slot = (u16, u16);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub area: Rect,
    pub cell: (f32, f32),
    /// The first column is the last one of the screen, as on a Mac.
    pub right: bool,
}
impl Room {
    pub fn cols(&self) -> u16 {
        ((self.area.w / self.cell.0) as u16).max(1)
    }
    pub fn rows(&self) -> u16 {
        ((self.area.h / self.cell.1) as u16).max(1)
    }
    pub fn of(&self, s: Slot) -> Rect {
        let x = if self.right { self.area.right() - (s.0 as f32 + 1.0) * self.cell.0 } else { self.area.x + s.0 as f32 * self.cell.0 };
        rect(x, self.area.y + s.1 as f32 * self.cell.1, self.cell.0, self.cell.1)
    }
    /// The place nearest to a point.
    pub fn at(&self, x: f32, y: f32) -> Slot {
        let c = if self.right { self.area.right() - x } else { x - self.area.x } / self.cell.0;
        let r = (y - self.area.y) / self.cell.1;
        ((c.max(0.0) as u16).min(self.cols() - 1), (r.max(0.0) as u16).min(self.rows() - 1))
    }
    fn there(&self, s: Slot) -> bool {
        s.0 < self.cols() && s.1 < self.rows()
    }
    /// Down each column, one after the other. When all is full, things lie on each other.
    pub fn nth(&self, i: usize) -> Slot {
        let (c, r) = (self.cols() as usize, self.rows() as usize);
        let i = i % (c * r);
        ((i / r) as u16, (i % r) as u16)
    }
    fn free(&self, taken: &HashSet<Slot>) -> Slot {
        let n = self.cols() as usize * self.rows() as usize;
        (0..n).map(|i| self.nth(i)).find(|s| !taken.contains(s)).unwrap_or(self.nth(taken.len()))
    }
    /// The free place nearest to this one.
    fn near(&self, s: Slot, taken: &HashSet<Slot>) -> Slot {
        let far = |q: Slot| (q.0 as f32 - s.0 as f32).abs() * self.cell.0 + (q.1 as f32 - s.1 as f32).abs() * self.cell.1;
        let n = self.cols() as usize * self.rows() as usize;
        (0..n).map(|i| self.nth(i)).filter(|q| !taken.contains(q)).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(s)
    }
}

/// Where everything is. What was put somewhere stays there, the rest fills the first free places.
pub fn settle(keys: &[String], kept: &BTreeMap<String, Slot>, room: &Room) -> Vec<Slot> {
    let mut taken = HashSet::new();
    let mut out: Vec<Option<Slot>> = keys.iter().map(|k| kept.get(k).copied().filter(|s| room.there(*s) && taken.insert(*s))).collect();
    for s in &mut out {
        if s.is_none() {
            let f = room.free(&taken);
            taken.insert(f);
            *s = Some(f);
        }
    }
    out.into_iter().flatten().collect()
}

/// Some of them are carried `by` columns to the inside and rows down. Who is not carried stays where it is.
pub fn carry(at: &mut [Slot], which: &[usize], by: (i32, i32), room: &Room) {
    let mut taken: HashSet<Slot> = at.iter().enumerate().filter(|(i, _)| !which.contains(i)).map(|(_, s)| *s).collect();
    for i in which {
        let go = |v: u16, d: i32, n: u16| (v as i32 + d).clamp(0, n as i32 - 1) as u16;
        let to = (go(at[*i].0, by.0, room.cols()), go(at[*i].1, by.1, room.rows()));
        at[*i] = if taken.contains(&to) { room.near(to, &taken) } else { to };
        taken.insert(at[*i]);
    }
}

/// The next thing in a direction. Things in the same row or column come before nearer ones aside of it.
pub fn step(at: &[Slot], from: Option<usize>, s: Step, right: bool) -> Option<usize> {
    let order = |i: &usize| at[*i];
    let first = (0..at.len()).min_by_key(order);
    let Some(f) = from.and_then(|i| at.get(i)) else { return first };
    let (dx, dy) = match s {
        Step::Left => (if right { 1 } else { -1 }, 0),
        Step::Right => (if right { -1 } else { 1 }, 0),
        Step::Up => (0, -1),
        Step::Down => (0, 1),
        Step::First => return first,
        Step::Last => return (0..at.len()).max_by_key(order),
        Step::Page(_) => return from,
    };
    (0..at.len())
        .filter_map(|i| {
            let (x, y) = (at[i].0 as i32 - f.0 as i32, at[i].1 as i32 - f.1 as i32);
            let (along, aside) = (x * dx + y * dy, (x * dy).abs() + (y * dx).abs());
            (along > 0).then_some((along + aside * 3, i))
        })
        .min()
        .map(|x| x.1)
        .or(from)
}

/// Things of a kind that lie together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pile {
    Pictures,
    Films,
    Music,
    Pdfs,
    Documents,
    Sheets,
    Slides,
    Code,
    Archives,
    Apps,
    Others,
}
impl Pile {
    /// Folders lie on their own.
    pub fn of(k: Kind) -> Option<Pile> {
        Some(match k {
            Kind::Folder => return None,
            Kind::App | Kind::Link => Pile::Apps,
            Kind::Image => Pile::Pictures,
            Kind::Video => Pile::Films,
            Kind::Audio => Pile::Music,
            Kind::Pdf => Pile::Pdfs,
            Kind::Markdown | Kind::Text | Kind::Document => Pile::Documents,
            Kind::Sheet => Pile::Sheets,
            Kind::Slides => Pile::Slides,
            Kind::Code => Pile::Code,
            Kind::Archive | Kind::Disk => Pile::Archives,
            Kind::Font | Kind::Other => Pile::Others,
        })
    }
    pub fn label(self) -> &'static str {
        match self {
            Pile::Pictures => tr("Images"),
            Pile::Films => tr("Videos"),
            Pile::Music => tr("Music"),
            Pile::Pdfs => tr("PDF documents"),
            Pile::Documents => tr("Documents"),
            Pile::Sheets => tr("Spreadsheets"),
            Pile::Slides => tr("Presentations"),
            Pile::Code => tr("Source code"),
            Pile::Archives => tr("Archives"),
            Pile::Apps => tr("Apps"),
            Pile::Others => tr("Other files"),
        }
    }
}

/// What is seen at one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// The number of an item.
    One(usize),
    /// A stack, of how many, and whether what is in it lies next to it now.
    Pile(Pile, usize, bool),
}
/// Stacks first, each followed by what is in it if it is open; then what lies on its own.
/// A stack of one would only be in the way.
pub fn stacked(items: &[Item], open: &[Pile]) -> Vec<Thing> {
    let mut piles: BTreeMap<Pile, Vec<usize>> = BTreeMap::new();
    let mut alone = vec![];
    for (i, it) in items.iter().enumerate() {
        match Pile::of(it.kind) {
            Some(p) => piles.entry(p).or_default().push(i),
            None => alone.push(i),
        }
    }
    let mut out = vec![];
    for (p, mut v) in piles {
        if v.len() == 1 {
            alone.insert(0, v[0]);
            continue;
        }
        // The newest on top.
        v.sort_by_key(|i| std::cmp::Reverse(items[*i].added.max(items[*i].modified)));
        let on = open.contains(&p);
        out.push(Thing::Pile(p, v.len(), on));
        if on {
            out.extend(v.into_iter().map(Thing::One));
        }
    }
    out.extend(alone.into_iter().map(Thing::One));
    out
}
/// The things in a stack that can be seen on top of it, the first is the uppermost.
pub fn top(items: &[Item], p: Pile, n: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..items.len()).filter(|i| Pile::of(items[*i].kind) == Some(p)).collect();
    v.sort_by_key(|i| std::cmp::Reverse(items[*i].added.max(items[*i].modified)));
    v.truncate(n);
    v
}

/// What is known of an icon from one time to the next: its folder does not matter, its name does.
pub fn key(path: &str) -> String {
    path.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn room(right: bool) -> Room {
        Room { area: rect(10.0, 40.0, 1000.0, 500.0), cell: (100.0, 120.0), right }
    }
    fn item(name: &str, added: i64) -> Item {
        Item { name: name.into(), path: name.into(), kind: Kind::of(name, !name.contains('.')), size: 0, modified: 0, added, hidden: false, from: None }
    }
    #[test]
    fn places() {
        let r = room(true);
        assert_eq!((r.cols(), r.rows()), (10, 4));
        assert_eq!(r.of((0, 0)), rect(910.0, 40.0, 100.0, 120.0));
        assert_eq!(room(false).of((1, 2)), rect(110.0, 280.0, 100.0, 120.0));
        for right in [true, false] {
            let r = room(right);
            for i in 0..40 {
                let q = r.of(r.nth(i));
                assert_eq!(r.at(q.cx(), q.cy()), r.nth(i));
            }
        }
        assert_eq!(r.at(-500.0, 9000.0), (9, 3));
    }
    #[test]
    fn what_was_put_somewhere_stays() {
        let r = room(true);
        let k: Vec<String> = ["a", "b", "c", "d"].map(String::from).into();
        let kept = [("b".to_string(), (0, 0)), ("c".to_string(), (5, 3)), ("d".to_string(), (40, 0))].into();
        assert_eq!(settle(&k, &kept, &r), [(0, 1), (0, 0), (5, 3), (0, 2)]);
        // Two at one place, as after a screen got smaller.
        let kept = [("a".to_string(), (2, 2)), ("b".to_string(), (2, 2))].into();
        assert_eq!(settle(&k[..2], &kept, &r), [(2, 2), (0, 0)]);
        // More than fit.
        let many: Vec<String> = (0..50).map(|i| i.to_string()).collect();
        assert_eq!(settle(&many, &BTreeMap::new(), &r).len(), 50);
    }
    #[test]
    fn carried_together() {
        let r = room(true);
        let mut at = vec![(0, 0), (0, 1), (1, 0), (3, 3)];
        carry(&mut at, &[0, 1], (1, 0), &r);
        // The first finds somebody there and goes beside him, the second has its place.
        assert_eq!((at[2], at[3]), ((1, 0), (3, 3)));
        let all: HashSet<Slot> = at.iter().copied().collect();
        assert_eq!(all.len(), 4);
        let mut at = vec![(0, 0), (0, 1)];
        carry(&mut at, &[0, 1], (0, 1), &r);
        assert_eq!(at, [(0, 1), (0, 2)]);
        carry(&mut at, &[0], (-9, 90), &r);
        assert_eq!(at[0], (0, 3));
    }
    #[test]
    fn the_keyboard_goes_where_it_looks() {
        let at = [(0, 0), (0, 1), (1, 0), (2, 1)];
        assert_eq!(step(&at, None, Step::Down, true), Some(0));
        assert_eq!(step(&at, Some(0), Step::Down, true), Some(1));
        assert_eq!(step(&at, Some(0), Step::Left, true), Some(2));
        assert_eq!(step(&at, Some(0), Step::Right, true), Some(0));
        assert_eq!(step(&at, Some(0), Step::Right, false), Some(2));
        assert_eq!(step(&at, Some(1), Step::Left, true), Some(3));
        assert_eq!(step(&at, Some(0), Step::Last, true), Some(3));
        assert_eq!(step(&[], None, Step::Down, true), None);
    }
    #[test]
    fn of_a_kind_together() {
        let v = [item("a.png", 1), item("b.jpg", 5), item("folder", 0), item("x.pdf", 0), item("c.webp", 3)];
        assert_eq!(stacked(&v, &[]), [Thing::Pile(Pile::Pictures, 3, false), Thing::One(3), Thing::One(2)]);
        assert_eq!(stacked(&v, &[Pile::Pictures])[..4], [Thing::Pile(Pile::Pictures, 3, true), Thing::One(1), Thing::One(4), Thing::One(0)]);
        assert_eq!(top(&v, Pile::Pictures, 2), [1, 4]);
    }
}
