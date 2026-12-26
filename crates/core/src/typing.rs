//! Short words that turn into longer text while typing. Only the last few letters are ever known here, and only
//! as long as nothing else happens.

#[derive(Debug, Default)]
pub struct Typed {
    last: String,
}
const KEEP: usize = 32;

impl Typed {
    pub fn forget(&mut self) {
        self.last.clear();
    }
    pub fn back(&mut self) {
        self.last.pop();
    }
    /// One more letter. When it ends a short word: how many letters to take away, and what to write instead.
    /// The letter that ended it has not been counted.
    pub fn letter(&mut self, c: char, all: &[(String, String)]) -> Option<(usize, String)> {
        // The short word may have signs in it itself, such as `;mail`.
        let ends = c.is_whitespace() || ".,!?:;)\"'".contains(c);
        if ends {
            let hit = all.iter().filter(|(s, _)| self.ends_with(s)).max_by_key(|(s, _)| s.len());
            if let Some((short, long)) = hit {
                let n = short.chars().count();
                let typed: String = self.last.chars().skip(self.last.chars().count() - n).collect();
                let mut long = long.clone();
                // At the start of a sentence it begins like one.
                if typed.chars().next().is_some_and(char::is_uppercase) && !short.chars().next().is_some_and(char::is_uppercase) {
                    let mut c = long.chars();
                    long = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
                }
                self.last.clear();
                return Some((n, long));
            }
        }
        if c.is_control() || c.is_whitespace() {
            self.last.clear();
            self.last.push(' ');
        } else {
            self.last.push(c);
            while self.last.chars().count() > KEEP {
                self.last.remove(0);
            }
        }
        None
    }
    fn ends_with(&self, short: &str) -> bool {
        let n = short.chars().count();
        let have: Vec<char> = self.last.chars().collect();
        if n == 0 || n > have.len() {
            return false;
        }
        let (before, tail) = have.split_at(have.len() - n);
        let mut same = true;
        for (i, (a, b)) in tail.iter().zip(short.chars()).enumerate() {
            same &= *a == b || i == 0 && a.to_lowercase().eq(b.to_lowercase());
        }
        same && before.last().is_none_or(|c| !c.is_alphanumeric())
    }
}
/// `omw = On my way`, the way it is typed in the settings.
pub fn parse(line: &str) -> Option<(String, String)> {
    let (a, b) = line.split_once('=')?;
    let (a, b) = (a.trim(), b.trim());
    (!a.is_empty() && !b.is_empty() && !a.contains(char::is_whitespace) && a.chars().count() <= KEEP - 2).then(|| (a.into(), b.into()))
}

/// Turns the steps of a wheel into an even movement.
#[derive(Debug, Default)]
pub struct Wheel {
    left: f32,
    rest: f32,
    ticks: u32,
    since: f32,
}
/// How long it takes until about two thirds of the way are done.
const TAU: f32 = 0.075;
impl Wheel {
    /// The wheel has turned by so much, 120 for one step.
    pub fn turn(&mut self, by: f32) {
        if self.left * by < 0.0 {
            // The other way: at once.
            *self = Wheel::default();
        }
        // Turned quickly it goes further, as on a Mac.
        self.ticks = if self.since < 0.09 { self.ticks + 1 } else { 0 };
        self.since = 0.0;
        self.left += by * (1.0 + (self.ticks.saturating_sub(2) as f32 * 0.12).min(1.6));
    }
    /// What to turn in this moment, or nothing any more.
    pub fn step(&mut self, dt: f32) -> Option<i32> {
        self.since += dt;
        if self.left == 0.0 {
            return None;
        }
        let part = self.left * (1.0 - (-dt / TAU).exp());
        // The end of it would take forever.
        let part = if self.left.abs() < 2.0 || part.abs() >= self.left.abs() {
            self.left
        } else if part.abs() < 1.0 {
            part.signum()
        } else {
            part
        };
        self.left -= part;
        self.rest += part;
        let whole = if self.left == 0.0 { self.rest.round() } else { self.rest.trunc() };
        self.rest -= whole;
        if self.left == 0.0 {
            self.rest = 0.0;
        }
        Some(whole as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list() -> Vec<(String, String)> {
        ["omw = on my way", ";m = ada@example.com", "w = no"].iter().filter_map(|l| parse(l)).collect()
    }
    fn run(s: &str) -> Vec<(usize, String)> {
        let mut t = Typed::default();
        s.chars().filter_map(|c| t.letter(c, &list())).collect()
    }
    #[test]
    fn short_words_become_long() {
        assert_eq!(run("so omw "), [(3, "on my way".into())]);
        assert_eq!(run("Omw!"), [(3, "On my way".into())]);
        assert_eq!(run("to ;m,"), [(2, "ada@example.com".into())]);
        assert!(run("showomw omwx om w1 ").is_empty());
        let mut t = Typed::default();
        "omx".chars().for_each(|c| drop(t.letter(c, &list())));
        t.back();
        t.letter('w', &list());
        assert!(t.letter(' ', &list()).is_some());
    }
    #[test]
    fn lines() {
        assert_eq!(parse("a b = c"), None);
        assert_eq!(parse("x ="), None);
        assert_eq!(parse("url = https://a.b/?c=d"), Some(("url".into(), "https://a.b/?c=d".into())));
    }
    #[test]
    fn a_step_arrives_whole() {
        for by in [120.0, -120.0, 360.0] {
            let mut w = Wheel { since: 9.0, ..Default::default() };
            w.turn(by);
            let v: Vec<i32> = std::iter::from_fn(|| w.step(1.0 / 60.0)).collect();
            assert_eq!(v.iter().sum::<i32>(), by as i32);
            assert!(v.len() > 8 && v.len() < 60, "{}", v.len());
            assert!(v[0].abs() > v[v.len() / 2].abs());
        }
    }
    #[test]
    fn quick_turns_go_further_and_back_is_at_once() {
        let mut w = Wheel::default();
        let mut sum = 0;
        for _ in 0..10 {
            w.turn(120.0);
            for _ in 0..3 {
                sum += w.step(1.0 / 60.0).unwrap_or(0);
            }
        }
        w.turn(-120.0);
        assert!(w.step(1.0 / 60.0).unwrap() < 0);
        assert!(sum > 1000);
    }
}
