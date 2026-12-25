//! Coloured marks on files. They are kept in a file of our own, so nothing is written into anybody's
//! files; the number Windows gives a file on its disk finds it again after it was moved or renamed.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Their names and colours. One is a bit in a mask, in this order, so the order never changes.
pub const TAGS: [(&str, u32); 7] = [("Red", 0xff5b52), ("Orange", 0xff9f2e), ("Yellow", 0xf7cc2f), ("Green", 0x47c95b), ("Blue", 0x3a94ff), ("Purple", 0xb968f0), ("Grey", 0x98989f)];

/// Which file on which disk.
pub type Id = (u64, u64);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Entry {
    path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<Id>,
    tags: u8,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tags(BTreeMap<String, Entry>);

fn key(path: &str) -> String {
    path.trim_end_matches('\\').to_lowercase()
}

impl Tags {
    pub fn of(&self, path: &str) -> u8 {
        if self.0.is_empty() {
            return 0;
        }
        self.0.get(&key(path)).map_or(0, |e| e.tags)
    }
    /// Put one on, or take it off.
    pub fn set(&mut self, path: &str, tag: usize, on: bool, id: impl FnOnce() -> Option<Id>) {
        let e = self.0.entry(key(path)).or_insert_with(|| Entry { path: path.into(), id: id(), tags: 0 });
        let bit = 1u8 << (tag % TAGS.len());
        e.tags = if on { e.tags | bit } else { e.tags & !bit };
        if e.tags == 0 {
            self.0.remove(&key(path));
        }
    }
    /// Everything with this one, in the order of the alphabet.
    pub fn with(&self, tag: usize) -> Vec<String> {
        self.0.values().filter(|e| e.tags & (1 << tag) != 0).map(|e| e.path.clone()).collect()
    }
    /// Those in use, as a mask.
    pub fn used(&self) -> u8 {
        self.0.values().fold(0, |a, e| a | e.tags)
    }
    /// Something is somewhere else now, and with a folder everything in it.
    pub fn moved(&mut self, from: &str, to: &str) -> bool {
        let (from, to) = (from.trim_end_matches('\\'), to.trim_end_matches('\\'));
        let k = key(from);
        let below = format!("{k}\\");
        let gone: Vec<String> = self.0.keys().filter(|x| **x == k || x.starts_with(&below)).cloned().collect();
        for g in &gone {
            let mut e = self.0.remove(g).unwrap();
            // The key can be of another length than the path, so what is below is taken from the path itself.
            let rest: String = e.path.chars().skip(from.chars().count()).collect();
            e.path = format!("{to}{rest}");
            // On another disk it has another number.
            if e.path.get(..2).map(str::to_lowercase) != from.get(..2).map(str::to_lowercase) {
                e.id = None;
            }
            self.0.insert(key(&e.path), e);
        }
        !gone.is_empty()
    }
    /// All of them with their numbers, to see whether they are still there.
    pub fn all(&self) -> Vec<(String, Option<Id>)> {
        self.0.values().map(|e| (e.path.clone(), e.id)).collect()
    }
    pub fn known(&mut self, path: &str, id: Id) -> bool {
        match self.0.get_mut(&key(path)) {
            Some(e) if e.id != Some(id) => {
                e.id = Some(id);
                true
            }
            _ => false,
        }
    }
    pub fn forget(&mut self, path: &str) -> bool {
        self.0.remove(&key(path)).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn some() -> Tags {
        let mut t = Tags::default();
        t.set(r"C:\Work\Plan.txt", 0, true, || Some((1, 7)));
        t.set(r"C:\Work\Plan.txt", 4, true, || panic!("known already"));
        t.set(r"C:\Work", 4, true, || None);
        t.set(r"C:\Workshop", 2, true, || None);
        t
    }
    #[test]
    fn on_and_off() {
        let mut t = some();
        assert_eq!(t.of(r"c:\work\plan.TXT"), 0b10001);
        assert_eq!(t.of(r"C:\Work\"), 0b10000);
        assert_eq!(t.used(), 0b10101);
        assert_eq!(t.with(4), [r"C:\Work", r"C:\Work\Plan.txt"]);
        t.set(r"C:\Work\Plan.txt", 0, false, || None);
        t.set(r"C:\Work\Plan.txt", 4, false, || None);
        assert_eq!((t.of(r"C:\Work\Plan.txt"), t.all().len()), (0, 2));
    }
    #[test]
    fn they_go_along() {
        let mut t = some();
        assert!(t.moved(r"C:\Work", r"C:\Old\Work 2"));
        assert_eq!(t.of(r"C:\Old\Work 2\Plan.txt"), 0b10001);
        assert_eq!((t.of(r"C:\Work"), t.of(r"C:\Workshop")), (0, 0b100));
        assert_eq!(t.all().iter().find(|e| e.0.ends_with("Plan.txt")).unwrap().1, Some((1, 7)));
        // A file on another disk is another file.
        t.moved(r"C:\Old\Work 2\Plan.txt", r"D:\Plan.txt");
        assert_eq!(t.all().iter().find(|e| e.0 == r"D:\Plan.txt").unwrap().1, None);
        assert!(t.known(r"D:\Plan.txt", (2, 9)) && !t.known(r"D:\Plan.txt", (2, 9)));
        assert!(!t.moved(r"C:\Nothing", r"C:\Else"));
    }
    #[test]
    fn written_and_read() {
        let t = some();
        assert_eq!(serde_json::from_str::<Tags>(&serde_json::to_string(&t).unwrap()).unwrap(), t);
    }
    #[test]
    fn letters_that_change_their_length() {
        let mut t = Tags::default();
        t.set("C:\\İstanbul\\a.txt", 1, true, || None);
        t.moved("C:\\İstanbul", "C:\\B");
        assert_eq!(t.of("C:\\B\\a.txt"), 2);
    }
}
