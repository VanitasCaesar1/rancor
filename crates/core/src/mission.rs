//! Where the windows go when all of them are shown next to each other: each stays near the place it
//! has on the desktop, and all of them are as large as fits.
use rancor_shapes::{rect, Rect};

/// The room between two of them; the name of the one that is pointed at fits below it.
pub const GAP: f32 = 34.0;
/// None is shown larger than this part of its size, so that it is clear at a glance what one is looking at.
const MOST: f32 = 0.86;

/// How much larger a small window is shown than the others, so that it can still be recognised.
fn favour(r: &Rect, usual: f32) -> f32 {
    (usual / (r.w * r.h).max(1.0)).powf(0.18).clamp(1.0, 1.9)
}

/// Split `w`, which are in order, into `n` rows so that the widest is as narrow as possible.
/// Answers where each row ends.
fn rows(w: &[f32], n: usize) -> Vec<usize> {
    let sum = |a: usize, b: usize| w[a..b].iter().sum::<f32>() + GAP * (b - a - 1) as f32;
    // `best[k][i]`: the widest of k+1 rows made of the first i, and where the last of them starts.
    let mut best = vec![vec![(f32::MAX, 0usize); w.len() + 1]; n];
    for (i, b) in best[0].iter_mut().enumerate().skip(1) {
        *b = (sum(0, i), 0);
    }
    for k in 1..n {
        for i in k + 1..=w.len() {
            for j in k..i {
                let v = best[k - 1][j].0.max(sum(j, i));
                if v < best[k][i].0 {
                    best[k][i] = (v, j);
                }
            }
        }
    }
    let (mut out, mut end) = (vec![w.len()], w.len());
    for k in (1..n).rev() {
        end = best[k][end].1;
        out.push(end);
    }
    out.reverse();
    out
}

/// The places for windows that are at `at` now, inside `area`, in the same order.
pub fn spread(at: &[Rect], area: Rect) -> Vec<Rect> {
    if at.is_empty() || area.w <= 0.0 || area.h <= 0.0 {
        return at.to_vec();
    }
    let mut sizes: Vec<f32> = at.iter().map(|r| r.w * r.h).collect();
    sizes.sort_by(f32::total_cmp);
    let usual = sizes[sizes.len() / 2];
    let more: Vec<f32> = at.iter().map(|r| favour(r, usual)).collect();
    let mut order: Vec<usize> = (0..at.len()).collect();
    // From the top; what is at the same height goes from the left.
    order.sort_by(|a, b| at[*a].cy().total_cmp(&at[*b].cy()).then(at[*a].cx().total_cmp(&at[*b].cx())).then(a.cmp(b)));

    let mut best: Option<(f32, Vec<Vec<usize>>)> = None;
    for n in 1..=at.len().min(6) {
        let wide: Vec<f32> = order.iter().map(|i| at[*i].w * more[*i]).collect();
        let (mut from, mut list) = (0, vec![]);
        for end in rows(&wide, n) {
            let mut row = order[from..end].to_vec();
            row.sort_by(|a, b| at[*a].cx().total_cmp(&at[*b].cx()).then(a.cmp(b)));
            list.push(row);
            from = end;
        }
        let high: f32 = list.iter().map(|r| r.iter().map(|i| at[*i].h * more[*i]).fold(0.0, f32::max)).sum();
        let mut k = (area.h - GAP * (n - 1) as f32) / high;
        for r in &list {
            let w: f32 = r.iter().map(|i| at[*i].w * more[*i]).sum();
            k = k.min((area.w - GAP * (r.len() - 1) as f32) / w);
        }
        if k > 0.0 && best.as_ref().is_none_or(|b| k > b.0 * 1.02) {
            best = Some((k, list));
        }
    }
    // So many that not even the gaps fit: a plain grid.
    let Some((k, list)) = best else {
        let cols = (at.len() as f32).sqrt().ceil() as usize;
        let (w, h) = (area.w / cols as f32, area.h / at.len().div_ceil(cols) as f32);
        return at
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let cell = rect(area.x + (i % cols) as f32 * w, area.y + (i / cols) as f32 * h, w, h);
                let k = (w * 0.9 / r.w).min(h * 0.9 / r.h).min(MOST);
                cell.center(r.w * k, r.h * k)
            })
            .collect();
    };
    let size = |i: usize| {
        let k = (k * more[i]).min(MOST);
        (at[i].w * k, at[i].h * k)
    };
    let highs: Vec<f32> = list.iter().map(|r| r.iter().map(|i| size(*i).1).fold(0.0, f32::max)).collect();
    let mut y = area.cy() - (highs.iter().sum::<f32>() + GAP * (list.len() - 1) as f32) / 2.0;
    let mut out = vec![Rect::default(); at.len()];
    for (row, high) in list.iter().zip(highs) {
        let mut x = area.cx() - (row.iter().map(|i| size(*i).0).sum::<f32>() + GAP * (row.len() - 1) as f32) / 2.0;
        for i in row {
            let (w, h) = size(*i);
            out[*i] = rect(x.round(), (y + (high - h) / 2.0).round(), w, h);
            x += w + GAP;
        }
        y += high + GAP;
    }
    out
}

/// The next one in a direction, seen from `from`; the nearest one, where being straight ahead counts most.
pub fn next(all: &[Rect], from: Option<usize>, (dx, dy): (f32, f32)) -> Option<usize> {
    let Some(f) = from.and_then(|i| all.get(i)) else {
        return (!all.is_empty()).then_some(0);
    };
    let far = |r: &Rect| {
        let (x, y) = (r.cx() - f.cx(), r.cy() - f.cy());
        let (ahead, aside) = (x * dx + y * dy, (x * dy).abs() + (y * dx).abs());
        (ahead > 1.0).then_some(ahead + 2.5 * aside)
    };
    let best = all.iter().enumerate().filter(|(i, _)| Some(*i) != from).filter_map(|(i, r)| Some((i, far(r)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|b| b.0);
    best.or(from)
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: Rect = Rect { x: 40.0, y: 100.0, w: 1456.0, h: 640.0 };

    fn some(n: usize) -> Vec<Rect> {
        // Anywhere, but always the same.
        let mut s = 7u32;
        let mut r = |a: f32, b: f32| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            a + (b - a) * (s >> 8) as f32 / 16777216.0
        };
        (0..n).map(|_| rect(r(0.0, 900.0), r(0.0, 500.0), r(200.0, 1536.0), r(150.0, 840.0))).collect()
    }

    #[test]
    fn they_fit_and_do_not_touch() {
        for n in 1..40 {
            let at = some(n);
            let to = spread(&at, AREA);
            for (i, a) in to.iter().enumerate() {
                assert!(a.x >= AREA.x - 1.0 && a.right() <= AREA.right() + 1.0 && a.y >= AREA.y - 1.0 && a.bottom() <= AREA.bottom() + 1.0, "{n}: {a:?}");
                assert!(((a.w / a.h) / (at[i].w / at[i].h) - 1.0).abs() < 0.01, "shape kept");
                assert!(a.w <= at[i].w, "never larger");
                assert!(a.w > 8.0);
                for b in &to[i + 1..] {
                    assert!(!a.inset(1.0, 1.0).meets(&b.inset(1.0, 1.0)), "{n}: {a:?} {b:?}");
                }
            }
        }
    }
    #[test]
    fn even_a_hundred() {
        let to = spread(&some(130), rect(0.0, 0.0, 500.0, 300.0));
        assert!(to.iter().all(|r| r.w > 0.0 && r.h > 0.0));
    }
    #[test]
    fn side_by_side_stays_side_by_side() {
        let to = spread(&[rect(768.0, 0.0, 768.0, 800.0), rect(0.0, 0.0, 768.0, 800.0)], AREA);
        assert!(to[1].right() < to[0].x && to[0].cy() == to[1].cy());
        // One above the other stays that way too, if they are wide.
        let to = spread(&[rect(0.0, 420.0, 1536.0, 400.0), rect(0.0, 0.0, 1536.0, 400.0)], AREA);
        assert!(to[1].bottom() < to[0].y);
    }
    #[test]
    fn a_single_one_is_large_but_not_as_large_as_it_was() {
        let to = spread(&[rect(100.0, 100.0, 600.0, 400.0)], AREA)[0];
        assert!((to.w - 600.0 * MOST).abs() < 1.0);
        assert!((to.cx() - AREA.cx()).abs() < 1.0);
    }
    #[test]
    fn small_ones_can_be_recognised() {
        let to = spread(&[rect(0.0, 0.0, 1536.0, 820.0), rect(0.0, 0.0, 1536.0, 820.0), rect(600.0, 300.0, 300.0, 200.0)], AREA);
        assert!(to[2].w / 300.0 > to[0].w / 1536.0 * 1.4);
    }
    #[test]
    fn arrows_find_the_neighbour() {
        let all = [rect(0.0, 0.0, 100.0, 100.0), rect(200.0, 0.0, 100.0, 100.0), rect(0.0, 200.0, 100.0, 100.0), rect(210.0, 190.0, 100.0, 100.0)];
        assert_eq!(next(&all, None, (1.0, 0.0)), Some(0));
        assert_eq!(next(&all, Some(0), (1.0, 0.0)), Some(1));
        assert_eq!(next(&all, Some(0), (0.0, 1.0)), Some(2));
        assert_eq!(next(&all, Some(2), (1.0, 0.0)), Some(3));
        assert_eq!(next(&all, Some(3), (1.0, 0.0)), Some(3));
        assert_eq!(next(&[], None, (1.0, 0.0)), None);
    }
}
