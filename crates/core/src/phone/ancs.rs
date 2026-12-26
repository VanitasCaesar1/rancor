//! The Apple Notification Center Service. The phone names a notification by a number, and everything else about it is
//! asked for, one question at a time.
//! https://developer.apple.com/library/archive/documentation/CoreBluetooth/Reference/AppleNotificationCenterServiceSpecification/
use super::low;
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Other,
    Call,
    Missed,
    Voicemail,
    Social,
    Schedule,
    Mail,
    /// A call that goes on.
    Talking,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub uid: u32,
    /// `com.apple.MobileSMS`
    pub app: String,
    /// What that app is called, in the language of the phone.
    pub name: String,
    pub title: String,
    pub subtitle: String,
    pub body: String,
    /// Local seconds.
    pub at: Option<i64>,
    pub kind: Kind,
    pub silent: bool,
    /// It was there before we were.
    pub old: bool,
    /// What the two answers are called, if there are any: `Answer` and `Decline`, or only `Clear`.
    pub yes: Option<String>,
    pub no: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// To be written to the control point, one after another.
    Ask(Vec<u8>),
    Here(Notice),
    Gone(u32),
}
#[derive(Clone, Debug, PartialEq)]
enum Question {
    Note(u32),
    /// The name of an app, for the notice that waits for it.
    Name(Box<Notice>),
}

const ADDED: u8 = 0;
const REMOVED: u8 = 2;
const SILENT: u8 = 1;
const OLD: u8 = 4;
const YES: u8 = 8;
const NO: u8 = 16;
/// How much of the text of a notification is asked for.
const TEXT: u16 = 600;
const TITLE: u16 = 160;

/// From the moment the phone is there until it is gone. The numbers mean nothing afterwards.
#[derive(Default)]
pub struct Session {
    heads: HashMap<u32, (u8, u8)>,
    names: HashMap<String, String>,
    waiting: VecDeque<Question>,
    asked: Option<Question>,
    buf: Vec<u8>,
}
impl Session {
    /// Something came from the notification source.
    pub fn source(&mut self, b: &[u8]) -> Vec<Out> {
        let (Some(uid), [event, flags, kind, ..]) = (low(b, 4, 4), b) else { return vec![] };
        if *event == REMOVED {
            self.waiting.retain(|q| !matches!(q, Question::Note(u) if *u == uid));
            return if self.heads.remove(&uid).is_some() { vec![Out::Gone(uid)] } else { vec![] };
        }
        self.heads.insert(uid, (*flags, *kind));
        if !self.waiting.contains(&Question::Note(uid)) {
            // Somebody is calling now; what has been there for a while can wait.
            match (*kind, *event == ADDED && flags & OLD != 0) {
                (1, _) => self.waiting.push_front(Question::Note(uid)),
                (_, true) => self.waiting.push_back(Question::Note(uid)),
                _ => {
                    let at = self.waiting.iter().position(|q| matches!(q, Question::Note(u) if self.heads.get(u).is_some_and(|h| h.0 & OLD != 0))).unwrap_or(self.waiting.len());
                    self.waiting.insert(at, Question::Note(uid));
                }
            }
        }
        self.next().into_iter().collect()
    }
    /// Something came from the data source: a part of an answer.
    pub fn data(&mut self, b: &[u8]) -> Vec<Out> {
        let Some(q) = &self.asked else { return vec![] };
        self.buf.extend_from_slice(b);
        let done = match q {
            Question::Note(uid) => self.heads.get(uid).map_or(Some(None), |h| answer(&self.buf, 5, &wanted(h.0)).map(Some)),
            Question::Name(n) => answer(&self.buf, 2 + n.app.len(), &[0]).map(Some),
        };
        let Some(all) = done else {
            // Far longer than anything that was asked for: something is wrong with it.
            return if self.buf.len() > 8192 { self.failed() } else { vec![] };
        };
        let head = match q {
            Question::Note(uid) => self.buf.first() == Some(&0) && low(&self.buf, 1, 4) == Some(*uid),
            Question::Name(n) => self.buf.first() == Some(&1) && self.buf.get(1..1 + n.app.len()) == Some(n.app.as_bytes()),
        };
        if !head {
            return self.failed();
        }
        let mut out = vec![];
        self.buf.clear();
        match (self.asked.take().unwrap(), all) {
            // It went away while we asked.
            (Question::Note(_), None) => {}
            (Question::Note(uid), Some(a)) => {
                let (flags, kind) = self.heads[&uid];
                let get = |id: u8| a.iter().find(|x| x.0 == id).map(|x| x.1.trim().to_string()).unwrap_or_default();
                let label = |on: u8, id: u8| (flags & on != 0).then(|| get(id));
                let n = Notice {
                    uid,
                    app: get(0),
                    name: String::new(),
                    title: get(1),
                    subtitle: get(2),
                    body: get(3),
                    at: super::time(&get(5)),
                    kind: match kind {
                        1 => Kind::Call,
                        2 => Kind::Missed,
                        3 => Kind::Voicemail,
                        4 => Kind::Social,
                        5 => Kind::Schedule,
                        6 => Kind::Mail,
                        12 => Kind::Talking,
                        _ => Kind::Other,
                    },
                    silent: flags & SILENT != 0,
                    old: flags & OLD != 0,
                    yes: label(YES, 6),
                    no: label(NO, 7),
                };
                match self.names.get(&n.app) {
                    Some(name) => out.push(Out::Here(Notice { name: name.clone(), ..n })),
                    None => self.waiting.push_front(Question::Name(Box::new(n))),
                }
            }
            (Question::Name(n), a) => {
                let name = a.and_then(|a| a.into_iter().next()).map(|x| x.1).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| guess(&n.app));
                self.names.insert(n.app.clone(), name.clone());
                if self.heads.contains_key(&n.uid) {
                    out.push(Out::Here(Notice { name, ..*n }));
                }
            }
        }
        out.extend(self.next());
        out
    }
    /// The phone did not take the last question, or never answered it.
    pub fn failed(&mut self) -> Vec<Out> {
        self.buf.clear();
        let mut out = vec![];
        if let Some(Question::Name(n)) = self.asked.take() {
            if self.heads.contains_key(&n.uid) {
                out.push(Out::Here(Notice { name: guess(&n.app), ..*n }));
            }
        }
        out.extend(self.next());
        out
    }
    pub fn asking(&self) -> bool {
        self.asked.is_some()
    }
    fn next(&mut self) -> Option<Out> {
        if self.asked.is_some() {
            return None;
        }
        let q = self.waiting.pop_front()?;
        let mut b;
        match &q {
            Question::Note(uid) => {
                b = vec![0];
                b.extend(uid.to_le_bytes());
                for id in wanted(self.heads.get(uid).map_or(0, |h| h.0)) {
                    b.push(id);
                    match id {
                        1 | 2 => b.extend(TITLE.to_le_bytes()),
                        3 => b.extend(TEXT.to_le_bytes()),
                        _ => {}
                    }
                }
            }
            Question::Name(n) => {
                b = vec![1];
                b.extend(n.app.as_bytes());
                b.extend([0, 0]);
            }
        }
        self.asked = Some(q);
        Some(Out::Ask(b))
    }
}
/// What is asked about a notification with these flags. An answer that is not there would be an error.
fn wanted(flags: u8) -> Vec<u8> {
    let mut v = vec![0, 1, 2, 3, 5];
    v.extend((flags & YES != 0).then_some(6));
    v.extend((flags & NO != 0).then_some(7));
    v
}
/// The attributes after `skip` bytes, once all of them have arrived.
fn answer(b: &[u8], skip: usize, ids: &[u8]) -> Option<Vec<(u8, String)>> {
    let mut at = skip;
    let mut out = vec![];
    for _ in ids {
        let id = *b.get(at)?;
        let len = low(b, at + 1, 2)? as usize;
        let text = b.get(at + 3..at + 3 + len)?;
        out.push((id, String::from_utf8_lossy(text).into_owned()));
        at += 3 + len;
    }
    Some(out)
}
/// `com.example.PhotoBooth` without its name.
fn guess(app: &str) -> String {
    crate::i18n::capital(app.rsplit('.').next().unwrap_or(app))
}
/// The answer to a notification: `Answer` or `Decline`, or `Clear`.
pub fn act(uid: u32, yes: bool) -> Vec<u8> {
    let mut b = vec![2];
    b.extend(uid.to_le_bytes());
    b.push(!yes as u8);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(event: u8, flags: u8, kind: u8, uid: u32) -> Vec<u8> {
        let mut b = vec![event, flags, kind, 1];
        b.extend(uid.to_le_bytes());
        b
    }
    fn reply(start: &[u8], v: &[(u8, &str)]) -> Vec<u8> {
        let mut b = start.to_vec();
        for (id, s) in v {
            b.push(*id);
            b.extend((s.len() as u16).to_le_bytes());
            b.extend(s.as_bytes());
        }
        b
    }
    fn note(uid: u32) -> Vec<u8> {
        let mut b = vec![0];
        b.extend(uid.to_le_bytes());
        b
    }
    const NAME: &[u8] = b"\x01com.apple.MobileSMS\0";

    #[test]
    fn a_message_arrives_in_pieces() {
        let mut s = Session::default();
        let out = s.source(&head(0, NO, 4, 7));
        assert_eq!(out, [Out::Ask(vec![0, 7, 0, 0, 0, 0, 1, 160, 0, 2, 160, 0, 3, 88, 2, 5, 7])]);
        let all = reply(&note(7), &[(0, "com.apple.MobileSMS"), (1, "Zoë"), (2, ""), (3, "Lunch? 🍜"), (5, "20261226T101530"), (7, "Clear")]);
        let mut out = vec![];
        for part in all.chunks(20) {
            out.extend(s.data(part));
        }
        // Now it wants to know what that app is called.
        assert_eq!(out, [Out::Ask(b"\x01com.apple.MobileSMS\0\0".to_vec())]);
        let out = s.data(&reply(NAME, &[(0, "Messages")]));
        let [Out::Here(n)] = &out[..] else { panic!("{out:?}") };
        assert_eq!((n.uid, n.name.as_str(), n.title.as_str(), n.body.as_str(), n.kind), (7, "Messages", "Zoë", "Lunch? 🍜", Kind::Social));
        assert_eq!((n.yes.clone(), n.no.as_deref(), n.old), (None, Some("Clear"), false));
        // The next one from there does not ask again.
        s.source(&head(0, 0, 4, 8));
        let out = s.data(&reply(&note(8), &[(0, "com.apple.MobileSMS"), (1, "A"), (2, ""), (3, "B"), (5, "")]));
        assert!(matches!(&out[..], [Out::Here(n)] if n.name == "Messages" && n.at.is_none()));
        assert_eq!(s.source(&head(2, 0, 4, 8)), [Out::Gone(8)]);
        assert!(s.source(&head(2, 0, 4, 8)).is_empty());
    }
    #[test]
    fn a_call_does_not_wait_behind_what_is_old() {
        let mut s = Session::default();
        for i in 0..5 {
            s.source(&head(0, OLD, 0, i));
        }
        s.source(&head(0, 0, 4, 50));
        s.source(&head(0, YES | NO, 1, 99));
        let asked = |out: Vec<Out>| match &out[..] {
            [Out::Ask(b)] => low(b, 1, 4).unwrap(),
            o => panic!("{o:?}"),
        };
        // The first question was on its way already; then come the call, what is new, and the rest in order.
        let order: Vec<u32> = (0..6).map(|_| asked(s.failed())).collect();
        assert_eq!(order, [99, 50, 1, 2, 3, 4]);
        assert!(s.failed().is_empty() && !s.asking());
        assert_eq!((act(99, true), act(99, false)), (vec![2, 99, 0, 0, 0, 0], vec![2, 99, 0, 0, 0, 1]));
    }
    #[test]
    fn what_goes_away_or_makes_no_sense_does_not_stop_the_rest() {
        let mut s = Session::default();
        s.source(&head(0, 0, 0, 1));
        s.source(&head(0, 0, 0, 2));
        assert_eq!(s.source(&head(2, 0, 0, 1)), [Out::Gone(1)]);
        // The answer about the first still comes, and leads to the second question.
        let out = s.data(&reply(&note(1), &[(0, "a.b"), (1, ""), (2, ""), (3, ""), (5, "")]));
        assert!(matches!(&out[..], [Out::Ask(b)] if b[1] == 2), "{out:?}");
        // An answer to something else.
        assert!(s.data(&reply(&note(77), &[(0, "a.b"), (1, ""), (2, ""), (3, ""), (5, "")])).is_empty() && !s.asking());
        // Without a name the end of its identifier has to do.
        s.source(&head(0, 0, 0, 3));
        s.data(&reply(&note(3), &[(0, "com.example.chat"), (1, "T"), (2, ""), (3, ""), (5, "")]));
        let out = s.failed();
        assert!(matches!(&out[..], [Out::Here(n)] if n.name == "Chat"), "{out:?}");
        for b in [&[][..], &[0], &[0, 0, 0, 0, 0, 0, 0], &[255; 40]] {
            s.source(b);
            s.data(b);
        }
        // Endless nonsense is given up on.
        let mut s = Session::default();
        s.source(&head(0, 0, 0, 1));
        for _ in 0..100 {
            s.data(&[0xff; 180]);
        }
        assert!(!s.asking());
    }
}
