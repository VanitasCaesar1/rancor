//! OBEX, in which telephones hand over messages and contacts: like the web, but in small packets and with folders that one
//! walks into.
use std::io::{Error, ErrorKind, Read, Result, Write};

const NAME: u8 = 0x01;
const TYPE: u8 = 0x42;
const TARGET: u8 = 0x46;
const BODY: u8 = 0x48;
const LAST: u8 = 0x49;
pub const PARAMS: u8 = 0x4c;
const ID: u8 = 0xcb;

const CONTINUE: u8 = 0x90;
const OK: u8 = 0xa0;
/// The largest packet we take, and the largest answer in all.
const MOST: usize = 0x4000;
const ALL: usize = 32 << 20;

/// What the phone said instead of doing it.
pub fn refused(e: &Error) -> bool {
    matches!(e.kind(), ErrorKind::PermissionDenied)
}
fn no(code: u8) -> Error {
    match code & 0x7f {
        0x41 | 0x43 => Error::new(ErrorKind::PermissionDenied, "the phone does not allow it"),
        0x44 => Error::new(ErrorKind::NotFound, "not on the phone"),
        c => Error::other(format!("the phone said {c:#x}")),
    }
}
fn odd() -> Error {
    Error::new(ErrorKind::InvalidData, "not an answer")
}

#[derive(Default)]
struct Packet(Vec<u8>);
impl Packet {
    fn bytes(mut self, id: u8, b: &[u8]) -> Self {
        self.0.push(id);
        self.0.extend(((b.len() + 3) as u16).to_be_bytes());
        self.0.extend(b);
        self
    }
    fn name(self, s: &str) -> Self {
        let b: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_be_bytes).collect();
        self.bytes(NAME, &b)
    }
    fn kind(self, s: &str) -> Self {
        self.bytes(TYPE, &[s.as_bytes(), &[0]].concat())
    }
    fn id(mut self, id: Option<u32>) -> Self {
        if let Some(id) = id {
            self.0.push(ID);
            self.0.extend(id.to_be_bytes());
        }
        self
    }
}
/// The headers of an answer. What is broken off ends them.
fn headers(mut b: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = vec![];
    while let Some((&id, rest)) = b.split_first() {
        let (skip, len) = match id >> 6 {
            2 => (1, 1),
            3 => (1, 4),
            _ => match rest {
                [a, b, ..] => (3, (u16::from_be_bytes([*a, *b]) as usize).saturating_sub(3)),
                _ => break,
            },
        };
        let Some(v) = b.get(skip..skip + len) else { break };
        out.push((id, v));
        b = &b[skip + len..];
    }
    out
}
/// Settings of a question: each has a number and a value.
pub fn params(v: &[(u8, &[u8])]) -> Vec<u8> {
    v.iter().flat_map(|(id, b)| [&[*id, b.len() as u8][..], b].concat()).collect()
}

/// One connection to one service of the phone.
pub struct Client<S> {
    io: S,
    id: Option<u32>,
    most: usize,
}
impl<S: Read + Write> Client<S> {
    pub fn connect(io: S, target: &[u8; 16]) -> Result<Self> {
        let mut c = Client { io, id: None, most: 255 };
        let size = (MOST as u16).to_be_bytes();
        let p = Packet(vec![0x10, 0, size[0], size[1]]).bytes(TARGET, target);
        c.send(0x80, &p.0)?;
        let (code, b) = c.answer()?;
        if code != OK {
            return Err(no(code));
        }
        let most = b.get(2..4).ok_or_else(odd)?;
        c.most = (u16::from_be_bytes([most[0], most[1]]) as usize).clamp(255, MOST);
        c.id = headers(&b[4..]).iter().find(|h| h.0 == ID).and_then(|h| Some(u32::from_be_bytes(h.1.try_into().ok()?)));
        Ok(c)
    }
    fn send(&mut self, op: u8, b: &[u8]) -> Result<()> {
        let mut p = vec![op];
        p.extend(((b.len() + 3) as u16).to_be_bytes());
        p.extend(b);
        self.io.write_all(&p)?;
        self.io.flush()
    }
    fn answer(&mut self) -> Result<(u8, Vec<u8>)> {
        let mut h = [0; 3];
        self.io.read_exact(&mut h)?;
        let len = (u16::from_be_bytes([h[1], h[2]]) as usize).checked_sub(3).ok_or_else(odd)?;
        let mut b = vec![0; len];
        self.io.read_exact(&mut b)?;
        Ok((h[0], b))
    }
    /// Walk to a folder, from the top.
    pub fn go(&mut self, folders: &[&str]) -> Result<()> {
        for f in std::iter::once(&"").chain(folders) {
            // 2: do not make one if there is none.
            let p = Packet(vec![2, 0]).id(self.id).name_or_top(f);
            self.send(0x85, &p.0)?;
            let (code, _) = self.answer()?;
            if code != OK {
                return Err(no(code));
            }
        }
        Ok(())
    }
    /// Returns the settings of the answer and what was asked for.
    pub fn get(&mut self, kind: &str, name: &str, set: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
        let mut p = Packet::default().id(self.id).kind(kind);
        if !name.is_empty() {
            p = p.name(name);
        }
        if !set.is_empty() {
            p = p.bytes(PARAMS, set);
        }
        let (mut extra, mut body) = (vec![], vec![]);
        loop {
            self.send(0x83, &p.0)?;
            let (code, b) = self.answer()?;
            for (id, v) in headers(&b) {
                match id {
                    BODY | LAST => body.extend(v),
                    PARAMS => extra.extend(v),
                    _ => {}
                }
            }
            match code {
                OK => return Ok((extra, body)),
                CONTINUE if body.len() < ALL => p = Packet::default().id(self.id),
                CONTINUE => return Err(odd()),
                c => return Err(no(c)),
            }
        }
    }
    pub fn put(&mut self, kind: &str, name: &str, set: &[u8], body: &[u8]) -> Result<()> {
        let mut p = Packet::default().id(self.id).kind(kind).name(name);
        if !set.is_empty() {
            p = p.bytes(PARAMS, set);
        }
        let mut rest = body;
        loop {
            let room = self.most.saturating_sub(p.0.len() + 6).min(rest.len());
            let (now, later) = rest.split_at(room);
            rest = later;
            let last = rest.is_empty();
            p = p.bytes(if last { LAST } else { BODY }, now);
            self.send(if last { 0x82 } else { 0x02 }, &p.0)?;
            match self.answer()?.0 {
                OK if last => return Ok(()),
                CONTINUE if !last => {}
                c @ (OK | CONTINUE) => return Err(Error::other(format!("{c:#x} in the middle of it"))),
                c => return Err(no(c)),
            }
            p = Packet::default().id(self.id);
        }
    }
    pub fn close(mut self) {
        let p = Packet::default().id(self.id);
        let _ = self.send(0x81, &p.0);
        let _ = self.answer();
    }
}
impl Packet {
    fn name_or_top(self, f: &str) -> Self {
        // The top has a name without any letters, not even the last one.
        if f.is_empty() {
            self.bytes(NAME, &[])
        } else {
            self.name(f)
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A phone that says what it was told to, and remembers what it heard.
    #[derive(Default)]
    pub struct Fake {
        pub says: VecDeque<u8>,
        pub heard: Vec<u8>,
    }
    impl Fake {
        pub fn say(&mut self, code: u8, body: &[u8]) {
            self.says.push_back(code);
            self.says.extend(((body.len() + 3) as u16).to_be_bytes());
            self.says.extend(body);
        }
        pub fn welcome(&mut self, most: u16) {
            let m = most.to_be_bytes();
            self.say(OK, &[&[0x10, 0, m[0], m[1]][..], &[ID, 0, 0, 0, 9]].concat());
        }
    }
    impl Read for &mut Fake {
        fn read(&mut self, b: &mut [u8]) -> Result<usize> {
            // In small pieces, as a radio does.
            let n = b.len().min(self.says.len()).min(7);
            b.iter_mut().take(n).for_each(|x| *x = self.says.pop_front().unwrap());
            Ok(n)
        }
    }
    impl Write for &mut Fake {
        fn write(&mut self, b: &[u8]) -> Result<usize> {
            self.heard.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> Result<()> {
            Ok(())
        }
    }
    pub fn part(id: u8, b: &[u8]) -> Vec<u8> {
        Packet::default().bytes(id, b).0
    }
    /// The packets that were heard: what each wants, and its headers.
    pub fn packets(mut b: &[u8]) -> Vec<(u8, Vec<u8>)> {
        let mut out = vec![];
        while b.len() >= 3 {
            let len = u16::from_be_bytes([b[1], b[2]]) as usize;
            out.push((b[0], b[3..len].to_vec()));
            b = &b[len..];
        }
        out
    }

    #[test]
    fn a_long_answer_comes_in_parts() {
        let mut f = Fake::default();
        f.welcome(1024);
        f.say(CONTINUE, &[part(PARAMS, &[1, 1, 5]), part(BODY, b"Hello ")].concat());
        f.say(CONTINUE, &part(BODY, b"from "));
        f.say(OK, &part(LAST, b"here"));
        let mut c = Client::connect(&mut f, &[7; 16]).unwrap();
        let (set, body) = c.get("x-bt/thing", "inbox", &params(&[(1, &[0, 9])])).unwrap();
        assert_eq!((set.as_slice(), body.as_slice()), (&[1, 1, 5][..], &b"Hello from here"[..]));
        let heard = packets(&f.heard);
        assert_eq!(heard.iter().map(|p| p.0).collect::<Vec<_>>(), [0x80, 0x83, 0x83, 0x83]);
        assert_eq!(heard[0].1, [&[0x10, 0, 0x40, 0, TARGET, 0, 19][..], &[7; 16]].concat());
        // Every question carries the number of the connection, first of all.
        assert!(heard[1..].iter().all(|p| p.1.starts_with(&[ID, 0, 0, 0, 9])));
        let h = headers(&heard[1].1);
        assert_eq!(h[1], (TYPE, &b"x-bt/thing\0"[..]));
        assert_eq!(h[2].1, [0, b'i', 0, b'n', 0, b'b', 0, b'o', 0, b'x', 0, 0]);
        assert_eq!(h[3], (PARAMS, &[1, 2, 0, 9][..]));
    }
    #[test]
    fn what_is_sent_is_cut_to_what_the_phone_takes() {
        let mut f = Fake::default();
        f.welcome(255);
        for _ in 0..2 {
            f.say(CONTINUE, &[]);
        }
        f.say(OK, &[]);
        let text: Vec<u8> = (0..600).map(|i| i as u8).collect();
        Client::connect(&mut f, &[0; 16]).unwrap().put("x-bt/message", "outbox", &[], &text).unwrap();
        let heard = packets(&f.heard);
        assert_eq!(heard.iter().map(|p| p.0).collect::<Vec<_>>(), [0x80, 0x02, 0x02, 0x82]);
        assert!(heard.iter().all(|p| p.1.len() + 3 <= 255));
        let sent: Vec<u8> = heard[1..].iter().flat_map(|p| headers(&p.1).iter().filter(|h| matches!(h.0, BODY | LAST)).flat_map(|h| h.1.to_vec()).collect::<Vec<_>>()).collect();
        assert_eq!(sent, text);
    }
    #[test]
    fn a_refusal_is_told_apart_from_nonsense() {
        let mut f = Fake::default();
        f.say(0xc3, &[]);
        assert!(refused(&Client::connect(&mut f, &[0; 16]).err().unwrap()));
        let mut f = Fake::default();
        f.welcome(1024);
        f.say(OK, &[]);
        f.say(0xc4, &[]);
        let e = Client::connect(&mut f, &[0; 16]).unwrap().go(&["telecom", "msg"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::NotFound);
        for say in [&[][..], &[0xa0, 0, 1], &[0xa0, 0, 5, 1, 2], &[0xa0, 255, 255, 0]] {
            let mut f = Fake { says: say.iter().copied().collect(), ..Default::default() };
            assert!(Client::connect(&mut f, &[0; 16]).is_err());
        }
        assert!(headers(&[BODY, 0, 1]).len() <= 1 && headers(&[BODY, 9, 9, 1]).is_empty() && headers(&[ID, 1]).is_empty());
    }
}
