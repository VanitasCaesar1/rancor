//! The dock: what stands in it and in which order, how it spreads under the pointer, and how the
//! things in a folder come out of it.
use crate::config::{Rank, Spread};
use crate::listing::{extension, natural, Item};

/// Something in the dock. Apps and folders are given by their place in their lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Start,
    App(usize),
    Stack(usize),
    /// A minimised window.
    Small(isize),
    Bin,
    /// Room for what is being dragged in.
    Gap,
    Line(Line),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Between what always stays and what is only open.
    Apps,
    /// Before folders, windows and the bin.
    Places,
}

/// `pinned`: for each app in turn whether it stays in the dock; those come first.
pub fn things(pinned: &[bool], places: bool, stacks: usize, small: &[isize]) -> Vec<Thing> {
    let mut v = vec![Thing::Start];
    for (i, p) in pinned.iter().enumerate() {
        if !p && i > 0 && pinned[i - 1] {
            v.push(Thing::Line(Line::Apps));
        }
        v.push(Thing::App(i));
    }
    if places || !small.is_empty() {
        v.push(Thing::Line(Line::Places));
        v.extend((0..if places { stacks } else { 0 }).map(Thing::Stack));
        v.extend(small.iter().copied().map(Thing::Small));
        v.extend(places.then_some(Thing::Bin));
    }
    v
}

/// Make room in front of this app or folder, or behind the last one.
pub fn make_room(all: &mut Vec<Thing>, before: Thing) {
    let last = |f: fn(&Thing) -> bool, line| all.iter().rposition(f).or_else(|| all.iter().position(|t| *t == line)).map(|i| i + 1);
    let at = all.iter().position(|t| *t == before).or_else(|| match before {
        Thing::App(_) => last(|t| matches!(t, Thing::App(_)), Thing::Start),
        _ => last(|t| matches!(t, Thing::Stack(_)), Thing::Line(Line::Places)),
    });
    // The first app that does not stay has the line in front of it, and what is added goes before that.
    let line = at.and_then(|i| i.checked_sub(1)).filter(|i| all[*i] == Thing::Line(Line::Apps));
    if let Some(i) = line.or(at) {
        all.insert(i, Thing::Gap);
    }
}

/// How large something gets whose middle is at `mid` while the pointer is at `x`, and how far it moves aside.
/// `k` is 1 while the pointer is over the dock. The compositor does the same sum for everything it moves itself.
pub fn lens(mid: f32, x: f32, k: f32, reach: f32, growth: f32) -> (f32, f32) {
    let n = (1.0 - (mid - x).abs() / reach).max(0.0);
    let m = (growth - 1.0) * k;
    let way = m * reach * (0.5 - n * n * n * (1.0 - n / 2.0));
    (1.0 + m * n * n * (3.0 - 2.0 * n), if mid < x { -way } else { way })
}

/// How many apps used lately stay after they are closed, together with the open ones that are not pinned.
pub const LATELY: usize = 3;
/// An app was used: it is the first of the recent ones now.
pub fn used(recent: &mut Vec<String>, id: &str) -> bool {
    if recent.first().is_some_and(|r| r == id) {
        return false;
    }
    recent.retain(|r| r != id);
    recent.insert(0, id.into());
    recent.truncate(12);
    true
}
/// Those of them that are to be seen although they are closed.
pub fn lately(recent: &[String], open: usize, there: impl Fn(&str) -> bool) -> Vec<&str> {
    recent.iter().map(|r| r.as_str()).filter(|r| !there(r)).take(LATELY.saturating_sub(open)).collect()
}
/// The minimised windows in the order they were put away.
pub fn put_away(small: &mut Vec<isize>, now: &[isize]) {
    small.retain(|h| now.contains(h));
    // The list of windows goes from front to back.
    let new: Vec<isize> = now.iter().rev().filter(|h| !small.contains(h)).copied().collect();
    small.extend(new);
}

/// What a folder shows in the dock, the first of it first.
pub fn rank(items: &mut Vec<Item>, by: Rank) {
    items.retain(|i| !i.hidden && !i.name.eq_ignore_ascii_case("desktop.ini"));
    items.sort_by(|a, b| {
        let first = match by {
            Rank::Added => b.added.cmp(&a.added),
            Rank::Modified => b.modified.cmp(&a.modified),
            Rank::Kind => a.kind.cmp(&b.kind).then_with(|| extension(&a.name).cmp(&extension(&b.name))),
            Rank::Name => std::cmp::Ordering::Equal,
        };
        first.then_with(|| natural(a.shown(), b.shown()))
    });
}
/// The most that comes out as a fan.
pub const FAN: usize = 11;
/// How to show what is in a folder. A dock at the side has no room for a fan.
pub fn spread(view: Spread, upright: bool) -> Spread {
    match view {
        Spread::Auto | Spread::Fan if upright => Spread::Grid,
        Spread::Auto => Spread::Fan,
        v => v,
    }
}
/// How far to the right the thing at `i` of a fan is, in steps of the fan, and how far it leans, in radians.
/// The first one stands straight on the dock, and each one leans a little more than the one below it.
pub fn bend(i: usize) -> (f32, f32) {
    let (i, a, b) = (i as f32, 0.04, 0.0104);
    (a * i + b * i * i, if i == 0.0 { 0.0 } else { (a + 2.0 * b * i).atan() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::Kind;
    #[test]
    fn lines_only_where_there_is_something_on_both_sides() {
        use Thing::*;
        assert_eq!(things(&[true, true, false], false, 1, &[]), [Start, App(0), App(1), Line(super::Line::Apps), App(2)]);
        assert_eq!(things(&[false], true, 1, &[7]), [Start, App(0), Line(super::Line::Places), Stack(0), Small(7), Bin]);
        assert_eq!(things(&[true], false, 2, &[7]), [Start, App(0), Line(super::Line::Places), Small(7)]);
        assert_eq!(things(&[], false, 0, &[]), [Start]);
    }
    #[test]
    fn room_is_made_on_the_right_side_of_the_line() {
        use Thing::*;
        let room = |pinned: &[bool], stacks, before| {
            let mut v = things(pinned, true, stacks, &[]);
            make_room(&mut v, before);
            v.iter().position(|t| *t == Gap)
        };
        assert_eq!((room(&[true, true, false], 1, App(0)), room(&[true, true, false], 1, App(2)), room(&[true], 1, App(1))), (Some(1), Some(3), Some(2)));
        assert_eq!((room(&[true], 2, Stack(0)), room(&[true], 2, Stack(2)), room(&[true], 0, Stack(0))), (Some(3), Some(5), Some(3)));
        let mut v = things(&[true], false, 0, &[]);
        make_room(&mut v, Stack(0));
        assert_eq!(v, [Start, App(0)]);
    }
    #[test]
    fn under_the_lens_nothing_overlaps() {
        let (slot, reach, growth) = (56.0, 56.0 * 2.4, 1.6);
        assert_eq!(lens(100.0, 100.0, 1.0, reach, growth), (growth, 0.0));
        assert_eq!(lens(100.0, 100.0 + reach, 1.0, reach, growth).0, 1.0);
        for x in 0..600 {
            let at = |i: usize| {
                let mid = slot * (i as f32 + 0.5);
                let (s, by) = lens(mid, x as f32, 1.0, reach, growth);
                (mid + by - slot * s / 2.0, mid + by + slot * s / 2.0)
            };
            for i in 0..9 {
                assert!(at(i + 1).0 - at(i).1 > -slot * 0.07, "{i} at {x}: {:?} {:?}", at(i), at(i + 1));
            }
        }
        assert_eq!(lens(100.0, 90.0, 0.0, reach, growth), (1.0, 0.0));
    }
    #[test]
    fn closed_apps_stay_for_a_while() {
        let mut r = vec![];
        assert!(used(&mut r, "a") && used(&mut r, "b") && !used(&mut r, "b") && used(&mut r, "a"));
        assert_eq!(r, ["a", "b"]);
        used(&mut r, "c");
        used(&mut r, "d");
        assert_eq!(lately(&r, 1, |id| id == "d"), ["c", "a"]);
        assert!(lately(&r, 3, |_| false).is_empty() && lately(&r, 9, |_| false).is_empty());
    }
    #[test]
    fn windows_line_up_as_they_are_put_away() {
        let mut s = vec![];
        put_away(&mut s, &[3, 1]);
        put_away(&mut s, &[2, 3, 1]);
        assert_eq!(s, [1, 3, 2]);
        put_away(&mut s, &[2, 1]);
        assert_eq!(s, [1, 2]);
    }
    #[test]
    fn a_folder_begins_with_what_came_last() {
        let i = |name: &str, added: i64| Item { name: name.into(), path: name.into(), kind: Kind::of(name, false), size: 0, modified: -added, added, hidden: name.starts_with('.'), from: None };
        let mut v = vec![i("b10.txt", 5), i(".git", 9), i("a.zip", 7), i("b9.txt", 5), i("desktop.ini", 8)];
        let names = |v: &[Item]| v.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
        rank(&mut v, Rank::Added);
        assert_eq!(names(&v), ["a.zip", "b9.txt", "b10.txt"]);
        rank(&mut v, Rank::Modified);
        assert_eq!(names(&v), ["b9.txt", "b10.txt", "a.zip"]);
        rank(&mut v, Rank::Name);
        assert_eq!(names(&v), ["a.zip", "b9.txt", "b10.txt"]);
        assert_eq!((spread(Spread::Auto, false), spread(Spread::Fan, true), spread(Spread::List, true)), (Spread::Fan, Spread::Grid, Spread::List));
        assert_eq!(bend(0), (0.0, 0.0));
        let ((x, lean), (_, less)) = (bend(FAN), bend(FAN - 1));
        assert!((1.5..2.0).contains(&x) && less < lean && (14.0..16.0).contains(&lean.to_degrees()));
    }
}
