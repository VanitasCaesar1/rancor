//! What an iPhone says over Bluetooth to anything it is paired with: no app on it, no account, nothing on the internet.
//!
//! `ancs`: notifications and calls. `ams`: what plays. `obex` with `map` and `vcard`: messages and contacts, the way a
//! car asks for them. All of it only turns bytes into something else, so it can be checked without a phone.
pub mod ams;
pub mod ancs;
pub mod map;
pub mod obex;
pub mod store;
pub mod vcard;

/// `count` bytes from `at` on, as a number whose lowest byte comes first.
fn low(b: &[u8], at: usize, count: usize) -> Option<u32> {
    Some(b.get(at..at + count)?.iter().rev().fold(0, |n, x| n << 8 | *x as u32))
}

/// The digits by which two ways to write a telephone number are the same.
pub fn digits(number: &str) -> String {
    let all: String = number.chars().filter(|c| c.is_ascii_digit()).collect();
    // The country may be missing in one of them.
    all[all.len().saturating_sub(9)..].to_string()
}
/// Is it a number, and not the address of a mailbox or a word like `Bank`?
pub fn is_number(who: &str) -> bool {
    !who.contains('@') && who.chars().filter(|c| c.is_ascii_digit()).count() >= 3 && who.chars().all(|c| c.is_ascii_digit() || "+-() .*#\u{a0}".contains(c))
}

/// Local seconds from `20261226T101500`, with or without what follows.
pub fn time(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 15 || b[8] != b'T' || !s.is_ascii() {
        return None;
    }
    let n = |from: usize, len: usize| s[from..from + len].parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(4, 2)?, n(6, 2)?);
    let (h, min, sec) = (n(9, 2)?, n(11, 2)?, n(13, 2)?);
    let good = (1970..2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) && h < 24 && min < 60 && sec < 62;
    good.then(|| crate::date::Date::new(y as i32, m as u8, d as u8).at(h * 60 + min) + sec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    #[test]
    fn numbers_and_times() {
        assert_eq!(digits("+48 601 234 567"), digits("601-234-567"));
        assert_eq!(digits("12"), "12");
        assert!(is_number("+1 (555) 010-9999") && !is_number("me@example.com") && !is_number("Bank") && !is_number("T-Mobile 123"));
        assert_eq!(time("20261226T101530"), Some(Date::new(2026, 12, 26).at(615) + 30));
        assert_eq!(time("20261226T101530+0100"), time("20261226T101530"));
        assert!(time("20261326T101530").is_none() && time("").is_none() && time("2026-12-26T10:15").is_none() && time("żżżżżżżżżżżżżżż").is_none());
        assert_eq!((low(&[1, 2, 3, 4], 0, 4), low(&[1, 2], 1, 2)), (Some(0x04030201), None));
    }
}
