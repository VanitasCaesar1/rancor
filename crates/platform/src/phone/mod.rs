//! An iPhone, over Bluetooth: what it lets a watch have (its notifications, calls to take or turn down, its music and
//! its battery) and what it lets a car have (messages and contacts). Nothing is installed on it, and nothing leaves
//! the two. Without a phone nearby there is only one slow look every few minutes.
mod car;
mod link;
mod pair;

use crate::{util::thread, Post};
use rancor_core::phone::{ams, ancs, map::Message, vcard::Contact};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Devices::Enumeration::DevicePairingRequestedEventArgs;
use windows::Foundation::Deferral;
use windows::Storage::Streams::{DataReader, DataWriter, IBuffer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// Bluetooth is off, or this computer has none.
    NoBluetooth,
    /// No phone has been paired yet.
    #[default]
    None,
    Away,
    Joining,
    /// It is there but keeps its notifications to itself: "Share System Notifications" is off.
    Closed,
    Here,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Near {
    pub id: String,
    pub name: String,
}
/// Why messages or contacts did not come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shut {
    Away,
    /// The switch for it on the phone is off.
    Closed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    /// Somebody said no, on either side.
    Refused,
    /// It did not answer in time.
    Late,
    /// The phone still knows this computer, or the other way round.
    Stale,
    Other(i32),
}
pub enum Cmd {
    /// What an answer to a notification does is up to the app: take the call or decline it, or only put it away.
    Act {
        uid: u32,
        yes: bool,
    },
    Do(ams::Do),
    /// Be found by phones, and look for them.
    Meet(bool),
    Pair(String),
    /// The two numbers are the same.
    Same(bool),
    Retry,
    Messages,
    Text(String),
    Send {
        to: String,
        text: String,
    },
    Contacts,
}
#[derive(Clone, Debug)]
pub enum Event {
    Place(Place, String),
    /// The numbers of all notifications so far mean nothing any more.
    Fresh,
    Note(ancs::Notice),
    Gone(u32),
    Player(Option<ams::Player>),
    Battery(Option<u8>),
    Near(Vec<Near>),
    /// Do both show this number? Empty if there is none to compare.
    Pin(String, String),
    Paired(std::result::Result<String, Failed>),
    /// Phones cannot see this computer; they have to be found from here.
    Hidden,
    Messages(std::result::Result<Vec<Message>, Shut>),
    Text(String, String),
    Sent(std::result::Result<(), Shut>),
    Contacts(std::result::Result<Vec<Contact>, Shut>),
}

/// What comes together in the one thread that owns it all. The number says which connection it belongs to.
enum In {
    Cmd(Cmd),
    End,
    Source(u32, Vec<u8>),
    Data(u32, Vec<u8>),
    Player(u32, Vec<u8>),
    Commands(u32, Vec<u8>),
    Battery(u32, Vec<u8>),
    /// The phone came or went.
    There(bool),
    Opened(u32, std::result::Result<Box<link::Link>, link::Why>),
    /// A phone connected to us while we were looking for one.
    Came(String),
    Ask(DevicePairingRequestedEventArgs, Deferral, String, String),
    Paired(std::result::Result<u64, Failed>),
}

/// Connected for as long as this lives.
pub struct Phone(Sender<In>);
impl Phone {
    /// `address`: the phone that was chosen before, as `Event::Paired` gave it. Empty: the one that is paired.
    pub fn start(address: &str, post: Post<Event>) -> Self {
        let (tx, rx) = channel();
        let own = tx.clone();
        let address = u64::from_str_radix(address, 16).ok().filter(|a| *a != 0);
        thread("phone", move || {
            let mut s = Shell {
                tx: own,
                post,
                address,
                n: 0,
                state: None,
                link: None,
                opening: false,
                waiting: None,
                met: None,
                ask: None,
                pairing: false,
                session: Default::default(),
                late: None,
                player: Default::default(),
                car: None,
                wait: FIRST,
                next: Instant::now(),
                name: String::new(),
            };
            loop {
                let now = Instant::now();
                if s.late.is_some_and(|t| t <= now) {
                    let out = s.session.failed();
                    s.work(out);
                }
                if s.link.is_none() && !s.opening && s.next <= now {
                    s.open();
                }
                let due = [s.late, (s.link.is_none() && !s.opening).then_some(s.next)].into_iter().flatten().min();
                let got = match due {
                    Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match got {
                    Ok(In::End) | Err(RecvTimeoutError::Disconnected) => break,
                    Ok(m) => s.take(m),
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        });
        Phone(tx)
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.0.send(In::Cmd(c));
    }
}
impl Drop for Phone {
    fn drop(&mut self) {
        let _ = self.0.send(In::End);
    }
}

const FIRST: Duration = Duration::from_secs(10);
const LAST: Duration = Duration::from_secs(180);
const PATIENCE: Duration = Duration::from_secs(5);

struct Shell {
    tx: Sender<In>,
    post: Post<Event>,
    address: Option<u64>,
    n: u32,
    state: Option<Place>,
    name: String,
    link: Option<Box<link::Link>>,
    opening: bool,
    /// Tells when the phone that was not there comes.
    waiting: Option<link::Watch>,
    met: Option<pair::Meet>,
    ask: Option<(DevicePairingRequestedEventArgs, Deferral)>,
    pairing: bool,
    session: ancs::Session,
    /// When the answer that is missing will not come any more.
    late: Option<Instant>,
    player: ams::Player,
    car: Option<(u64, car::Car)>,
    wait: Duration,
    next: Instant,
}
impl Shell {
    fn place(&mut self, p: Place) {
        if self.state != Some(p) {
            self.state = Some(p);
            (self.post)(Event::Place(p, self.name.clone()));
        }
    }
    fn open(&mut self) {
        self.opening = true;
        self.n += 1;
        if self.state.is_none() || self.met.is_some() {
            self.place(Place::Joining);
        }
        let (n, tx, address) = (self.n, self.tx.clone(), self.address);
        thread("phone link", move || {
            let r = link::open(n, address, &tx);
            let _ = tx.send(In::Opened(n, r));
        });
    }
    /// Sooner the next time.
    fn hurry(&mut self) {
        self.wait = FIRST;
        self.next = Instant::now();
    }
    fn work(&mut self, out: Vec<ancs::Out>) {
        let mut out = std::collections::VecDeque::from(out);
        while let Some(o) = out.pop_front() {
            match o {
                ancs::Out::Here(n) => (self.post)(Event::Note(n)),
                ancs::Out::Gone(uid) => (self.post)(Event::Gone(uid)),
                ancs::Out::Ask(b) => {
                    if !self.link.as_ref().is_some_and(|l| l.ask(&b)) {
                        out.extend(self.session.failed());
                    }
                }
            }
        }
        self.late = self.session.asking().then(|| Instant::now() + PATIENCE);
    }
    fn lost(&mut self) {
        if self.link.take().is_some() {
            // Whatever still arrives from it is not for us.
            self.n += 1;
            self.session = Default::default();
            self.late = None;
            self.player = Default::default();
            (self.post)(Event::Player(None));
            (self.post)(Event::Battery(None));
            self.place(Place::Away);
        }
        self.car = None;
    }
    fn played(&self) {
        (self.post)(Event::Player(self.player.is_there().then(|| self.player.clone())));
    }
    fn car(&mut self, job: car::Job) {
        let Some(a) = self.link.as_ref().map(|l| l.address).or(self.address) else {
            return job.fail(&self.post, Shut::Away);
        };
        if self.car.as_ref().is_none_or(|c| c.0 != a) {
            self.car = Some((a, car::Car::start(a, self.post.clone())));
        }
        self.car.as_ref().unwrap().1.send(job);
    }
    fn take(&mut self, m: In) {
        match m {
            In::End => {}
            In::Cmd(c) => self.obey(c),
            In::Source(n, b) if n == self.n => {
                let out = self.session.source(&b);
                // The clock of a question does not start again because of something else.
                let late = self.late;
                self.work(out);
                self.late = late.or(self.late);
            }
            In::Data(n, b) if n == self.n => {
                let out = self.session.data(&b);
                self.work(out);
            }
            In::Player(n, b) if n == self.n => {
                if let Some(rest) = self.player.update(&b) {
                    if let Some(s) = self.link.as_ref().and_then(|l| l.whole(rest)) {
                        self.player.set(rest[0], rest[1], &s);
                    }
                }
                self.played();
            }
            In::Commands(n, b) if n == self.n => {
                self.player.commands(&b);
                self.played();
            }
            In::Battery(n, b) if n == self.n => (self.post)(Event::Battery(b.first().map(|b| (*b).min(100)))),
            In::Source(..) | In::Data(..) | In::Player(..) | In::Commands(..) | In::Battery(..) => {}
            In::There(true) if self.link.is_none() => self.hurry(),
            In::There(true) => {}
            In::There(false) if self.link.is_some() => {
                self.lost();
                self.wait = FIRST;
                self.next = Instant::now() + FIRST;
            }
            In::There(false) => {}
            In::Opened(n, r) => {
                self.opening = false;
                if n != self.n {
                    return;
                }
                match r {
                    Ok(l) => {
                        self.waiting = None;
                        self.address = Some(l.address);
                        self.name = l.name.clone();
                        self.session = Default::default();
                        self.player = Default::default();
                        (self.post)(Event::Fresh);
                        self.link = Some(l);
                        self.wait = FIRST;
                        self.met = None;
                        self.state = None;
                        self.place(Place::Here);
                        // What it had to say while we were opening is told again after we ask for it.
                        if !self.link.as_ref().unwrap().listen() {
                            self.lost();
                            self.next = Instant::now() + self.wait;
                        }
                    }
                    Err(why) => {
                        self.place(match &why {
                            link::Why::NoBluetooth => Place::NoBluetooth,
                            link::Why::None => Place::None,
                            link::Why::Closed(..) => Place::Closed,
                            link::Why::Away(_) | link::Why::Stranger(_) => Place::Away,
                        });
                        match why {
                            link::Why::Stranger(id) if self.met.is_some() && !self.pairing => self.pair(id),
                            link::Why::Closed(w) | link::Why::Away(Some(w)) => self.waiting = Some(w),
                            _ => self.waiting = None,
                        }
                        let most = if self.met.is_some() { FIRST } else { LAST };
                        self.next = Instant::now() + self.wait.min(most);
                        self.wait = (self.wait * 2).min(LAST);
                    }
                }
            }
            In::Came(id) => {
                if self.met.is_some() && !self.pairing && self.link.is_none() {
                    self.pair(id);
                }
            }
            In::Ask(args, wait, name, pin) => {
                self.answer(false);
                self.ask = Some((args, wait));
                (self.post)(Event::Pin(name, pin));
            }
            In::Paired(r) => {
                self.pairing = false;
                self.ask = None;
                if let Ok(a) = r {
                    if self.link.as_ref().is_some_and(|l| l.address != a) {
                        self.lost();
                    }
                    self.address = Some(a);
                    self.hurry();
                }
                (self.post)(Event::Paired(r.map(|a| format!("{a:012x}"))));
            }
        }
    }
    fn answer(&mut self, yes: bool) {
        if let Some((args, wait)) = self.ask.take() {
            if yes {
                let _ = args.Accept();
            }
            let _ = wait.Complete();
        }
    }
    fn pair(&mut self, id: String) {
        self.pairing = true;
        let tx = self.tx.clone();
        thread("phone pairing", move || {
            let r = pair::pair(&id, &tx);
            let _ = tx.send(In::Paired(r));
        });
    }
    fn obey(&mut self, c: Cmd) {
        match c {
            Cmd::Act { uid, yes } => {
                if let Some(l) = &self.link {
                    l.ask(&ancs::act(uid, yes));
                }
            }
            Cmd::Do(d) => {
                if let Some(l) = &self.link {
                    l.music(d as u8);
                }
            }
            Cmd::Meet(false) => {
                self.answer(false);
                self.met = None;
            }
            Cmd::Meet(true) => {
                if self.met.is_none() {
                    let m = pair::Meet::start(&self.tx, &self.post);
                    if !m.seen {
                        (self.post)(Event::Hidden);
                    }
                    self.met = Some(m);
                }
                if self.link.is_none() {
                    self.hurry();
                }
            }
            Cmd::Pair(id) => {
                if !self.pairing {
                    self.pair(id);
                }
            }
            Cmd::Same(yes) => self.answer(yes),
            Cmd::Retry => {
                if self.link.is_none() {
                    self.state = None;
                    self.hurry();
                }
            }
            Cmd::Messages => self.car(car::Job::Messages),
            Cmd::Text(h) => self.car(car::Job::Text(h)),
            Cmd::Send { to, text } => self.car(car::Job::Send { to, text }),
            Cmd::Contacts => self.car(car::Job::Contacts),
        }
    }
}

fn buffer(b: &[u8]) -> Result<IBuffer> {
    let w = DataWriter::new()?;
    w.WriteBytes(b)?;
    w.DetachBuffer()
}
fn bytes(b: &IBuffer) -> Result<Vec<u8>> {
    let r = DataReader::FromBuffer(b)?;
    let mut v = vec![0; r.UnconsumedBufferLength()? as usize];
    r.ReadBytes(&mut v)?;
    Ok(v)
}
