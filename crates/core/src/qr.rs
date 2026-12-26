//! A square code for the camera of a phone: up to about a hundred letters. A part of it may be unreadable.

/// For each size: how many bytes it holds, how many are added per block to repair it, how many blocks there are,
/// and where the small square in the corner is.
const SIZES: [(usize, usize, usize, usize); 6] = [(16, 10, 1, 0), (28, 16, 1, 18), (44, 26, 1, 22), (64, 18, 2, 26), (86, 24, 2, 30), (108, 16, 4, 34)];

/// `side` by `side`, dark or not, row by row. It needs four light ones around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub side: usize,
    pub dark: Vec<bool>,
}
impl Code {
    pub fn at(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.side + x]
    }
    /// Nothing if the text is too long.
    pub fn of(text: &str) -> Option<Code> {
        let b = text.as_bytes();
        let v = SIZES.iter().position(|s| b.len() + 2 <= s.0)?;
        let (room, extra, blocks, corner) = SIZES[v];
        // Bytes: four bits for the kind, eight for the length, the text, four that end it.
        let mut bits: Vec<bool> = vec![];
        let mut put = |n: usize, count: usize| (0..count).rev().for_each(|i| bits.push(n >> i & 1 == 1));
        put(4, 4);
        put(b.len(), 8);
        b.iter().for_each(|b| put(*b as usize, 8));
        put(0, 4);
        let mut data: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0, |n, b| n << 1 | *b as u8)).collect();
        for fill in [0xec, 0x11].into_iter().cycle().take(room - data.len()) {
            data.push(fill);
        }
        let parts: Vec<&[u8]> = data.chunks(room / blocks).collect();
        let repair: Vec<Vec<u8>> = parts.iter().map(|p| remainder(p, extra)).collect();
        let mut all: Vec<u8> = (0..room / blocks).flat_map(|i| parts.iter().map(move |p| p[i])).collect();
        all.extend((0..extra).flat_map(|i| repair.iter().map(move |r| r[i])));

        let side = 21 + 4 * v;
        let mut g = Grid { side, dark: vec![false; side * side], fixed: vec![false; side * side] };
        g.frame(corner);
        g.fill(&all);
        // Of the eight patterns laid over it, the one that is easiest to read.
        let best = (0..8).map(|m| g.masked(m)).min_by_key(|c| c.trouble())?;
        Some(best)
    }
    fn trouble(&self) -> usize {
        let n = self.side;
        let mut bad = 0;
        for turned in [false, true] {
            let at = |a: usize, b: usize| if turned { self.at(b, a) } else { self.at(a, b) };
            for y in 0..n {
                let mut run = 1;
                for x in 1..=n {
                    if x < n && at(x, y) == at(x - 1, y) {
                        run += 1;
                    } else {
                        bad += if run >= 5 { run - 2 } else { 0 };
                        run = 1;
                    }
                }
                // What looks like one of the large squares.
                const EYE: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
                for x in 0..=n - 11 {
                    let same = |back: bool| (0..11).all(|i| at(x + i, y) == EYE[if back { 10 - i } else { i }]);
                    bad += 40 * (same(false) as usize + same(true) as usize);
                }
            }
        }
        for y in 1..n {
            for x in 1..n {
                let c = self.at(x, y);
                bad += 3 * (c == self.at(x - 1, y) && c == self.at(x, y - 1) && c == self.at(x - 1, y - 1)) as usize;
            }
        }
        let dark = self.dark.iter().filter(|d| **d).count() * 100 / (n * n);
        bad + dark.abs_diff(50) / 5 * 10
    }
}

struct Grid {
    side: usize,
    dark: Vec<bool>,
    /// These are the same whatever it says.
    fixed: Vec<bool>,
}
impl Grid {
    fn set(&mut self, x: usize, y: usize, on: bool) {
        let i = y * self.side + x;
        (self.dark[i], self.fixed[i]) = (on, true);
    }
    fn square(&mut self, cx: usize, cy: usize, reach: usize) {
        for y in cy.saturating_sub(reach)..=(cy + reach).min(self.side - 1) {
            for x in cx.saturating_sub(reach)..=(cx + reach).min(self.side - 1) {
                let d = x.abs_diff(cx).max(y.abs_diff(cy));
                self.set(x, y, if reach == 4 { d != 2 && d != 4 } else { d != 1 });
            }
        }
    }
    fn frame(&mut self, corner: usize) {
        let n = self.side;
        for i in 0..n {
            self.set(i, 6, i % 2 == 0);
            self.set(6, i, i % 2 == 0);
        }
        for (x, y) in [(3, 3), (n - 4, 3), (3, n - 4)] {
            self.square(x, y, 4);
        }
        if corner > 0 {
            self.square(corner, corner, 2);
        }
        // Room for the number of the pattern.
        self.pattern(0);
    }
    fn pattern(&mut self, mask: usize) {
        // 0: a seventh of it may be lost.
        let mut rest = mask;
        for _ in 0..10 {
            rest = (rest << 1) ^ ((rest >> 9) * 0x537);
        }
        let bits = (mask << 10 | rest) ^ 0x5412;
        let bit = |i: usize| bits >> i & 1 == 1;
        let n = self.side;
        for i in 0..6 {
            self.set(8, i, bit(i));
        }
        self.set(8, 7, bit(6));
        self.set(8, 8, bit(7));
        self.set(7, 8, bit(8));
        for i in 9..15 {
            self.set(14 - i, 8, bit(i));
        }
        for i in 0..8 {
            self.set(n - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.set(8, n - 15 + i, bit(i));
        }
        self.set(8, n - 8, true);
    }
    /// Up and down in pairs of columns, from the right.
    fn fill(&mut self, all: &[u8]) {
        let n = self.side;
        let mut bits = all.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1));
        let mut right = n - 1;
        let mut up = true;
        loop {
            for k in 0..n {
                let y = if up { n - 1 - k } else { k };
                for x in [right, right - 1] {
                    let i = y * n + x;
                    if !self.fixed[i] {
                        self.dark[i] = bits.next().unwrap_or(false);
                    }
                }
            }
            up = !up;
            right = match right {
                1 => return,
                8 => 5,
                r => r - 2,
            };
        }
    }
    fn masked(&self, mask: usize) -> Code {
        let n = self.side;
        let mut g = Grid { side: n, dark: self.dark.clone(), fixed: self.fixed.clone() };
        for y in 0..n {
            for x in 0..n {
                let on = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                g.dark[y * n + x] ^= on && !g.fixed[y * n + x];
            }
        }
        g.pattern(mask);
        Code { side: n, dark: g.dark }
    }
}

fn times(a: u8, b: u8) -> u8 {
    (0..8).rev().fold(0u8, |z, i| (z << 1) ^ ((z >> 7) * 0x1d) ^ ((b >> i & 1) * a))
}
/// What is added to a block so that a part of it may be missing.
fn remainder(data: &[u8], count: usize) -> Vec<u8> {
    let mut by = vec![0; count];
    by[count - 1] = 1;
    let mut root = 1;
    for _ in 0..count {
        for j in 0..count {
            by[j] = times(by[j], root) ^ by.get(j + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let mut out = vec![0; count];
    for b in data {
        let f = b ^ out.remove(0);
        out.push(0);
        out.iter_mut().zip(&by).for_each(|(o, g)| *o ^= times(*g, f));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes_and_corners() {
        for (len, side) in [(1, 21), (14, 21), (15, 25), (62, 33), (84, 37), (106, 41)] {
            let c = Code::of(&"a".repeat(len)).unwrap();
            assert_eq!((c.side, c.dark.len()), (side, side * side));
            // The large squares, and light around them.
            for (x, y) in [(0, 0), (side - 7, 0), (0, side - 7)] {
                assert!(c.at(x, y) && c.at(x + 3, y + 3) && !c.at(x + 1, y + 1) && c.at(x + 6, y + 6));
            }
            assert!(!c.at(7, 7) && c.at(8, side - 8));
        }
        assert!(Code::of(&"a".repeat(107)).is_none());
    }
    #[test]
    fn the_added_bytes() {
        // The example everybody checks against: HELLO WORLD in the smallest size.
        let d = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        assert_eq!(remainder(&d, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
    }
}
