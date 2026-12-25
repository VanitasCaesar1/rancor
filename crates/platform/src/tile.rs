//! App icons for the dock. Windows icons come in every shape; here each one gets the same rounded tile, either in its own
//! colours or as clear glass with only the drawing on it.
use crate::image::Pixels;

/// How round the corners are, as a share of the size.
pub const ROUND: f32 = 0.235;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub clear: bool,
    pub dark: bool,
}

type Px = [f32; 4];

fn lum(p: Px) -> f32 {
    0.2126 * p[2] + 0.7152 * p[1] + 0.0722 * p[0]
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a).max(1e-4)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// `src` over `dst`, both premultiplied.
fn over(dst: Px, src: Px) -> Px {
    std::array::from_fn(|i| src[i] + dst[i] * (1.0 - src[3]))
}
fn grey(v: f32, a: f32) -> Px {
    [v * a, v * a, v * a, a]
}

/// A premultiplied pixel at a place between the pixels, 0–1.
fn at(p: &Pixels, x: f32, y: f32) -> Px {
    let (fx, fy) = (x * p.w as f32 - 0.5, y * p.h as f32 - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let get = |x: f32, y: f32| -> Px {
        if x < 0.0 || y < 0.0 || x >= p.w as f32 || y >= p.h as f32 {
            return [0.0; 4];
        }
        let i = (y as usize * p.w as usize + x as usize) * 4;
        std::array::from_fn(|k| p.bgra[i + k] as f32 / 255.0)
    };
    let (a, b, c, d) = (get(x0, y0), get(x0 + 1.0, y0), get(x0, y0 + 1.0), get(x0 + 1.0, y0 + 1.0));
    let (tx, ty) = (fx - x0, fy - y0);
    std::array::from_fn(|i| mix(mix(a[i], b[i], tx), mix(c[i], d[i], tx), ty))
}

/// How far a point is outside a rounded square of size 1; negative inside.
fn outside(x: f32, y: f32, inset: f32) -> f32 {
    let (half, r) = (0.5 - inset, (ROUND - inset).max(0.0));
    let (qx, qy) = ((x - 0.5).abs() - half + r, (y - 0.5).abs() - half + r);
    // A little squarer than a circle, so that the corner flows into the side.
    let (mx, my) = (qx.max(0.0), qy.max(0.0));
    (mx.powf(2.3) + my.powf(2.3)).powf(1.0 / 2.3) + qx.max(qy).min(0.0) - r
}

/// Does the icon fill the whole square already?
fn fills(p: &Pixels) -> bool {
    let n = 28;
    let on = (0..n * n).filter(|i| {
        let (x, y) = (((i % n) as f32 + 0.5) / n as f32, ((i / n) as f32 + 0.5) / n as f32);
        // A band along the edge, without the corners, which are round on most of them.
        let d = outside(x, y, 0.0);
        d < -0.06 && d > -0.13
    });
    let (mut all, mut solid) = (0, 0);
    for i in on {
        all += 1;
        solid += (at(p, ((i % n) as f32 + 0.5) / n as f32, ((i / n) as f32 + 0.5) / n as f32)[3] > 0.9) as i32;
    }
    solid * 100 >= all * 94
}
/// The value below which that share of them lies.
fn share(v: &mut [f32], s: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_unstable_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * s) as usize]
}

/// The icon on a tile of `px` pixels.
pub fn tile(p: &Pixels, px: u32, look: Look) -> Pixels {
    let whole = fills(p);
    // What stands freely gets some room around it.
    let size = if whole { 1.0 } else { 0.74 };
    let icon = |x: f32, y: f32| at(p, (x - 0.5) / size + 0.5, (y - 0.5) / size + 0.5);

    let n = 40usize;
    let grid: Vec<(f32, f32, Px)> = (0..n * n)
        .map(|i| {
            let (x, y) = (((i % n) as f32 + 0.5) / n as f32, ((i / n) as f32 + 0.5) / n as f32);
            (x, y, icon(x, y))
        })
        .filter(|(x, y, q)| q[3] > 0.5 && outside(*x, *y, 0.02) < 0.0)
        .collect();
    let plain = |q: Px| -> Px { [q[0] / q[3], q[1] / q[3], q[2] / q[3], 1.0] };
    let mut lums: Vec<f32> = grid.iter().map(|g| lum(plain(g.2))).collect();
    let (low, high) = (share(&mut lums, 0.04), share(&mut lums, 0.96));
    let mean = lums.iter().sum::<f32>() / lums.len().max(1) as f32;
    // The colour of the background is the one along the edge.
    let mut ground = [0.0f32; 4];
    for (c, g) in ground.iter_mut().enumerate().take(3) {
        let mut v: Vec<f32> = grid.iter().filter(|q| outside(q.0, q.1, 0.0) > -0.12).map(|q| plain(q.2)[c]).collect();
        *g = share(&mut v, 0.5);
    }
    let apart = |q: Px| (0..3).map(|i| (q[i] - ground[i]).powi(2)).sum::<f32>().sqrt();
    let mut far: Vec<f32> = grid.iter().map(|g| apart(plain(g.2))).collect();
    let far = share(&mut far, 0.95);

    // Dark drawings need a light tile, and the other way round.
    let light = if look.dark { mean < 0.24 } else { mean < 0.82 };
    let back = |y: f32| match (look.clear, look.dark) {
        (true, true) => grey(mix(0.16, 0.02, y), 0.46),
        (true, false) => grey(1.0, mix(0.62, 0.42, y)),
        (false, _) if light => grey(mix(0.99, 0.87, y), 1.0),
        (false, _) => grey(mix(0.24, 0.12, y), 1.0),
    };
    let ink = |q: Px| -> Px {
        if q[3] < 0.004 {
            return [0.0; 4];
        }
        if !look.clear {
            return q;
        }
        let c = plain(q);
        let a = if whole && far > 0.12 {
            step(0.14, 0.8, apart(c) / far)
        } else if high - low > 0.16 {
            // Lighter parts of the drawing are thicker glass.
            0.34 + 0.62 * step(low, high, lum(c))
        } else {
            0.92
        };
        grey(if look.dark { 0.97 } else { 0.13 }, q[3] * a * if look.dark { 0.94 } else { 0.86 })
    };

    let mut out = Vec::with_capacity((px * px * 4) as usize);
    let one = 1.0 / px as f32;
    let subs = [0.17, 0.5, 0.83];
    for yy in 0..px {
        for xx in 0..px {
            let mut sum = [0.0f32; 4];
            for sy in subs {
                for sx in subs {
                    let (x, y) = ((xx as f32 + sx) * one, (yy as f32 + sy) * one);
                    let d = outside(x, y, 0.0);
                    if d > 0.0 {
                        continue;
                    }
                    let mut c = over(back(y), ink(icon(x, y)));
                    // Light in the upper left edge, and a little where it leaves again.
                    let slant = ((x + y) / 2.0).clamp(0.0, 1.0);
                    let glint = mix(1.0, 0.12, step(0.0, 0.5, slant)).max(mix(0.12, 0.62, step(0.55, 1.0, slant)));
                    let rim = (1.0 - (-d / 0.022)).clamp(0.0, 1.0) * glint * if look.clear { 0.62 } else { 0.34 };
                    c = over(c, grey(1.0, rim));
                    for i in 0..4 {
                        sum[i] += c[i];
                    }
                }
            }
            out.extend(sum.map(|v| (v / 9.0 * 255.0).round().clamp(0.0, 255.0) as u8));
        }
    }
    Pixels { w: px, h: px, bgra: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn icon(f: impl Fn(f32, f32) -> [u8; 4]) -> Pixels {
        let n = 64;
        Pixels { w: n, h: n, bgra: (0..n * n).flat_map(|i| f((i % n) as f32 / n as f32, (i / n) as f32 / n as f32)).collect() }
    }
    fn px(p: &Pixels, x: f32, y: f32) -> [u8; 4] {
        let i = ((y * p.h as f32) as usize * p.w as usize + (x * p.w as f32) as usize) * 4;
        p.bgra[i..i + 4].try_into().unwrap()
    }
    const RED: [u8; 4] = [30, 30, 220, 255];
    #[test]
    fn every_tile_has_the_same_corners() {
        let square = icon(|_, _| RED);
        let dot = icon(|x, y| if (x - 0.5).hypot(y - 0.5) < 0.3 { RED } else { [0; 4] });
        for clear in [false, true] {
            for p in [&square, &dot] {
                let t = tile(p, 96, Look { clear, dark: true });
                assert_eq!(px(&t, 0.0, 0.0), [0; 4]);
                assert!(px(&t, 0.5, 0.02)[3] > 80);
            }
        }
    }
    #[test]
    fn colours_stay_and_clear_ones_have_none() {
        let white = |x: f32, y: f32| (x - 0.5).abs() < 0.15 && (y - 0.5).abs() < 0.15;
        let p = icon(|x, y| if white(x, y) { [255; 4] } else { RED });
        let t = tile(&p, 96, Look { clear: false, dark: true });
        assert_eq!(px(&t, 0.25, 0.5), RED);
        let t = tile(&p, 96, Look { clear: true, dark: true });
        let (sign, ground) = (px(&t, 0.5, 0.5), px(&t, 0.25, 0.5));
        assert!(sign[3] > 220 && sign[0] > 200, "{sign:?}");
        assert!(ground[0] == ground[2] && ground[3] < 150, "the background is glass: {ground:?}");
    }
}
