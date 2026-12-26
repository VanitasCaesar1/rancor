//! The iPhone next to the computer: its notifications go among those of Windows, its music into the island, its
//! calls and messages get a place of their own.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use rancor_core::config;
use rancor_core::edit::TextBox;
use rancor_core::phone::ams::{Do, Player};
use rancor_core::phone::ancs::{Kind, Notice};
use rancor_core::phone::map::{self, Message, Talk};
use rancor_core::phone::vcard::{name_of, Contact};
use rancor_core::phone::{digits, is_number, store};
use rancor_platform as os;
use rancor_platform::image::Pixels;
use rancor_platform::media::{self, Track};
use rancor_platform::notify::Note;
use rancor_platform::phone::{Cmd, Event, Failed, Near, Phone, Place, Shut};
use rancor_platform::util;
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// In front of what Apple calls an app: this one is on the phone.
pub const APP: &str = "phone:";
const SMS: &str = "phone:com.apple.MobileSMS";
/// The numbers of its notifications begin above those of Windows.
const HIGH: u32 = 1 << 31;
/// What was there before is only of interest for so long.
const OLD: i64 = 86_400;

/// What can be done with it.
#[derive(Clone, Debug, PartialEq)]
pub enum Dial {
    /// Find an iPhone, or no longer.
    Meet(bool),
    Near(String),
    /// Both show the same number.
    Same(bool),
    Retry,
    /// Take the call, or turn it down.
    Answer(bool),
    /// Show what was said with this one; or the search again.
    Talk(Option<String>),
    /// Ask for the messages again.
    Messages,
    /// Send what did not go out once more.
    Again,
}
pub struct Call {
    pub uid: u32,
    pub who: String,
    pub app: String,
    /// Not ringing any more.
    pub talking: bool,
    pub yes: bool,
    pub no: bool,
}
#[derive(Default)]
pub struct Mobile {
    link: Option<Phone>,
    pub place: Place,
    pub name: String,
    pub battery: Option<u8>,
    pub call: Option<Call>,
    taken: bool,
    /// What plays here, while something of the phone is shown.
    pub own: Option<Track>,
    player: Option<Player>,
    /// The song and its cover, if it has one.
    pub cover: Option<(String, Option<Arc<Pixels>>)>,
    asked: String,
    /// When it was here last, and whether its coming is still to be told.
    seen: Option<Instant>,
    greet: bool,

    pub meeting: bool,
    pub near: Vec<Near>,
    pub pairing: bool,
    /// Who, and the number to compare.
    pub pin: Option<(String, String)>,
    pub failed: Option<Failed>,
    pub hidden: bool,

    pub talks: Vec<Talk>,
    pub people: Vec<Contact>,
    /// Whose messages are open.
    pub who: Option<String>,
    pub loading: bool,
    pub shut: Option<Shut>,
    /// All of those that were too long for the list; nothing yet for those that are on their way.
    texts: HashMap<String, String>,
    /// On their way out, and whether the last one did not get there.
    pub sending: Vec<Message>,
    pub unsent: bool,
}
impl Mobile {
    pub fn say(&self, c: Cmd) {
        if let Some(l) = &self.link {
            l.send(c);
        }
    }
    pub fn called(&self) -> String {
        if self.name.is_empty() {
            "iPhone".into()
        } else {
            self.name.clone()
        }
    }
    /// The name of somebody, or the number.
    pub fn person(&self, who: &str) -> String {
        let t = || self.talks.iter().find(|t| t.who == who).map(|t| t.name.as_str()).filter(|n| !n.is_empty());
        name_of(&self.people, who).or_else(t).unwrap_or(who).to_string()
    }
    pub fn text<'a>(&'a self, m: &'a Message) -> &'a str {
        self.texts.get(&m.handle).filter(|t| !t.is_empty()).unwrap_or(&m.text)
    }
    /// What was said with somebody, with what is still on its way.
    pub fn said(&self, who: &str) -> Vec<&Message> {
        self.talks.iter().find(|t| same(&t.who, who)).into_iter().flat_map(|t| &t.all).chain(self.sending.iter().filter(|m| same(&m.who, who))).collect()
    }
    /// Those the list shows: who, and the last message if there is one.
    pub fn found(&self, wanted: &str) -> Vec<(String, Option<&Message>)> {
        let wanted = wanted.trim().to_lowercase();
        let fits = |s: &str| s.to_lowercase().contains(&wanted);
        let mut out: Vec<(String, Option<&Message>)> = self.talks.iter().filter(|t| wanted.is_empty() || fits(&self.person(&t.who)) || fits(&t.who)).map(|t| (t.who.clone(), t.all.last())).collect();
        if !wanted.is_empty() {
            for c in self.people.iter().filter(|c| fits(&c.name) || c.ways.iter().any(|w| fits(w))) {
                for w in &c.ways {
                    if !out.iter().any(|o| same(&o.0, w)) {
                        out.push((w.clone(), None));
                    }
                }
            }
            if is_number(&wanted) && !out.iter().any(|o| same(&o.0, &wanted)) {
                out.push((wanted, None));
            }
        }
        out
    }
}
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || is_number(a) && is_number(b) && digits(a) == digits(b)
}
/// Is it from the phone?
pub fn is(n: &Note) -> bool {
    n.aumid.starts_with(APP)
}
fn note(n: &Notice, shift: i64) -> Note {
    let body = [n.subtitle.as_str(), n.body.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    Note { id: HIGH | n.uid, app: n.name.clone(), aumid: format!("{APP}{}", n.app), title: n.title.clone(), body, at: n.at.map_or_else(util::now, |t| t - shift), face: None }
}
/// The picture of one of its apps, kept once it was fetched.
pub fn store_icon(bundle: &str) -> Option<Pixels> {
    if bundle.is_empty() || !bundle.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b)) {
        return None;
    }
    let path = util::data_dir().join("phone").join(format!("{bundle}.png"));
    if let Ok(p) = os::image::load(&path.to_string_lossy(), 128) {
        return Some(p);
    }
    let address = store::app(&os::web::get(&store::app_address(bundle)).ok()?)?;
    let mut p = os::image::decode(&os::web::fetch(&address, 2 << 20, |_| {}).ok()?, 128).ok()?;
    p.round(p.w as f32 * 0.225);
    let _ = std::fs::create_dir_all(path.parent()?);
    let _ = os::image::save_png(&path, &p);
    Some(p)
}

impl App {
    /// The settings about it are different now, or it is the beginning.
    pub fn phone_changed(&mut self, was: &config::Mobile) {
        let now = self.st.cfg.phone.clone();
        let fresh = now.pictures && !crate::icons::STORE.swap(now.pictures, Relaxed);
        if fresh {
            // Those that could not be had before.
            self.st.icons.borrow_mut().retain(|k, i| !k.starts_with(APP) || i.is_some());
        }
        // An automatic check does not call anybody.
        let on = now.on && !self.run.hands_off;
        if on != self.st.phone.link.is_some() {
            self.st.phone = Mobile { own: self.st.phone.own.take(), ..Default::default() };
            self.st.notes.retain(|n| !is(n));
            if on {
                self.st.phone.link = Some(Phone::start(&now.address, self.link.post(Msg::Phone)));
            }
        }
        if !now.notes && was.notes {
            self.st.notes.retain(|n| !is(n));
        }
        if !now.calls {
            self.st.phone.call = None;
        }
        if !now.battery {
            self.st.phone.battery = None;
        }
        self.tune();
        self.dirty |= topic::NOTES | topic::POWER | topic::PILL | topic::VIEW;
    }

    pub fn phone(&mut self, e: Event) {
        if self.st.phone.link.is_none() {
            return;
        }
        let cfg = self.st.cfg.phone.clone();
        let p = &mut self.st.phone;
        match e {
            Event::Place(place, name) => {
                if !name.is_empty() {
                    p.name = name;
                }
                if place == Place::Here && p.place != place {
                    p.greet = p.seen.is_none_or(|t| t.elapsed() > Duration::from_secs(120));
                    (p.meeting, p.pairing, p.failed) = (false, false, None);
                    (p.pin, p.near) = (None, vec![]);
                }
                if p.place == Place::Here && place != p.place {
                    p.seen = Some(Instant::now());
                    p.call = None;
                }
                p.place = place;
                if place == Place::Here && self.panel() == Some(&What::Messages) {
                    self.open_messages();
                }
                self.dirty |= topic::VIEW | topic::PILL | topic::NOTES;
            }
            Event::Fresh => {
                p.call = None;
                self.st.notes.retain(|n| !is(n));
                self.dirty |= topic::NOTES;
            }
            Event::Note(n) => self.phone_note(n, &cfg),
            Event::Gone(uid) => {
                if p.call.as_ref().is_some_and(|c| c.uid == uid) {
                    p.call = None;
                    if std::mem::take(&mut p.taken) {
                        self.flash(Flash::Taken, 3000);
                    }
                    self.dirty |= topic::PILL;
                }
                let id = HIGH | uid;
                if self.st.toast.as_ref().is_some_and(|t| t.note.id == id && is(&t.note)) {
                    self.st.toast = None;
                }
                self.st.notes.retain(|n| n.id != id || !is(n));
                self.dirty |= topic::NOTES;
            }
            Event::Player(x) => {
                p.player = x;
                self.tune();
            }
            Event::Battery(v) => {
                let v = v.filter(|_| cfg.battery);
                let low = v.is_some_and(|v| v <= 20) && p.battery.is_some_and(|b| b > 20);
                p.battery = v;
                if v.is_some() && (std::mem::take(&mut p.greet) || low) {
                    self.flash(Flash::Phone(v), 3500);
                }
                self.dirty |= topic::POWER | topic::VIEW;
            }
            Event::Near(v) => {
                p.near = v;
                self.dirty |= topic::VIEW;
            }
            Event::Pin(name, pin) => {
                (p.pin, p.pairing, p.failed) = (Some((name, pin)), true, None);
                if !matches!(self.panel(), Some(What::Settings(Page::Phone))) {
                    self.open(What::Settings(Page::Phone), None, None);
                }
                self.dirty |= topic::VIEW;
            }
            Event::Paired(r) => {
                (p.pin, p.pairing) = (None, false);
                match r {
                    Ok(address) => self.set(|c| c.phone.address = address),
                    Err(f) => p.failed = Some(f),
                }
                self.dirty |= topic::VIEW;
            }
            Event::Hidden => {
                p.hidden = true;
                self.dirty |= topic::VIEW;
            }
            Event::Messages(r) => {
                p.loading = false;
                match r {
                    Ok(all) => {
                        let kept = |m: &Message| all.iter().any(|x| x.mine && same(&x.who, &m.who) && x.at >= m.at - 300 && m.text.starts_with(x.text.trim_end_matches('…')));
                        p.sending.retain(|m| !kept(m));
                        (p.talks, p.shut) = (map::talks(&all), None);
                        self.read_whole();
                    }
                    Err(s) => p.shut = Some(s),
                }
                self.dirty |= topic::NOTES | topic::VIEW;
            }
            Event::Text(h, t) => {
                p.texts.insert(h, t.trim().into());
                self.dirty |= topic::NOTES;
            }
            Event::Sent(r) => {
                p.unsent = r.is_err();
                if p.unsent {
                    let last = p.sending.pop().map(|m| m.text).unwrap_or_default();
                    // It goes back to where it was written, unless something else is there by now.
                    if self.st.draft(Field::Reply).is_empty() {
                        self.st.drafts.insert(Field::Reply, TextBox::new(&last));
                    }
                } else {
                    self.later(Tick::Talks, 2500);
                }
                self.dirty |= topic::NOTES | topic::EDIT;
            }
            Event::Contacts(r) => {
                p.people = r.unwrap_or_default();
                self.dirty |= topic::NOTES;
            }
        }
    }
    fn phone_note(&mut self, n: Notice, cfg: &config::Mobile) {
        if matches!(n.kind, Kind::Call | Kind::Talking) {
            if cfg.calls && !self.quiet() {
                let who = if n.title.is_empty() { n.subtitle.clone() } else { n.title.clone() };
                crate::uia::announce(self, &format!("{}: {who}", n.name));
                self.st.phone.call = Some(Call { uid: n.uid, who, app: n.name, talking: n.kind == Kind::Talking, yes: n.yes.is_some(), no: n.no.is_some() });
                self.dirty |= topic::PILL;
            }
            return;
        }
        if !cfg.notes {
            return;
        }
        let shift = util::local_now() - util::now();
        let x = note(&n, shift);
        if n.old && util::now() - x.at > OLD {
            return;
        }
        self.st.names.insert(x.aumid.clone(), n.name);
        // The same message has come to the app on the computer.
        let twice = |o: &Note| !is(o) && o.title == x.title && o.body == x.body && (o.at - x.at).abs() < 180;
        if self.st.notes.iter().any(twice) {
            return;
        }
        let known = self.st.notes.iter().any(|o| o.id == x.id);
        self.st.notes.retain(|o| o.id != x.id);
        let at = self.st.notes.iter().position(|o| o.at <= x.at).unwrap_or(self.st.notes.len());
        self.st.notes.insert(at, x.clone());
        self.dirty |= topic::NOTES;
        if x.aumid == SMS && self.panel() == Some(&What::Messages) {
            self.later(Tick::Talks, 1200);
        }
        let muted = [&x.aumid, &self.st.sender(&x)].iter().any(|id| self.st.cfg.alerts.muted.contains(id));
        if !n.old && !n.silent && !known && !muted {
            self.toast(x);
        }
    }

    /// What plays: here, or on the phone if nothing does here.
    pub fn tune(&mut self) {
        let there = self.st.phone.player.clone().filter(|_| self.st.cfg.phone.music).map(|p| self.song_there(p));
        let here = self.st.phone.own.clone();
        let t = match (here, there) {
            (Some(h), Some(t)) => Some(if h.playing || !t.playing && !self.st.on_phone() { h } else { t }),
            (h, t) => h.or(t),
        };
        self.play(t);
    }
    fn song_there(&mut self, p: Player) -> Track {
        let known = || self.st.names.iter().find(|(k, n)| k.starts_with(APP) && **n == p.app).map(|(k, _)| k[APP.len()..].to_string());
        let app = format!("{APP}{}", store::player(&p.app).map(String::from).or_else(known).unwrap_or_else(|| p.app.clone()));
        self.st.names.entry(app.clone()).or_insert_with(|| p.app.clone());
        let key = format!("{}\n{}", p.title, p.artist);
        let cover = self.st.phone.cover.as_ref().filter(|c| c.0 == key).and_then(|c| c.1.clone());
        if self.st.phone.asked != key && self.st.cfg.phone.pictures && p.duration > 0.0 {
            self.st.phone.asked = key.clone();
            crate::jobs::cover(&self.link, key, p.title.clone(), p.artist.clone(), p.duration);
        }
        Track {
            app,
            cover,
            playing: p.playing,
            position: p.position,
            duration: p.duration,
            at: p.at,
            can_next: p.can(Do::Next),
            can_prev: p.can(Do::Prev),
            can_seek: false,
            sources: 1,
            title: p.title,
            artist: p.artist,
        }
    }
    pub fn play_on(&mut self, c: media::Cmd) {
        if !self.st.on_phone() {
            let _ = self.to.media.send(c);
            return;
        }
        let d = match c {
            media::Cmd::Toggle => Do::Toggle,
            media::Cmd::Next => Do::Next,
            media::Cmd::Prev => Do::Prev,
            _ => return,
        };
        self.st.phone.say(Cmd::Do(d));
    }

    pub fn dial(&mut self, d: Dial) {
        let p = &mut self.st.phone;
        match d {
            Dial::Meet(true) => {
                (p.meeting, p.hidden, p.failed) = (true, false, None);
                p.near.clear();
                p.say(Cmd::Meet(true));
            }
            Dial::Meet(false) => self.stop_meeting(),
            Dial::Near(id) => {
                (p.pairing, p.failed) = (true, None);
                p.say(Cmd::Pair(id));
            }
            Dial::Same(yes) => {
                p.pin = None;
                p.say(Cmd::Same(yes));
            }
            Dial::Retry => {
                p.place = Place::Joining;
                p.say(Cmd::Retry);
            }
            Dial::Answer(yes) => {
                if let Some(c) = &p.call {
                    p.say(Cmd::Act { uid: c.uid, yes });
                    // It is gone once the phone says so; turned down, there is nothing to wait for.
                    p.taken = yes;
                    if !yes {
                        p.call = None;
                    }
                }
                self.dirty |= topic::PILL;
            }
            Dial::Talk(who) => {
                (p.who, p.unsent) = (who, false);
                let on = p.who.is_some();
                self.st.drafts.insert(Field::Reply, TextBox::default());
                self.set_field(Some(if on { Field::Reply } else { Field::Talks }));
                self.read_whole();
            }
            Dial::Messages => self.ask_messages(),
            Dial::Again => {
                if let Some(to) = p.who.clone() {
                    let text = self.st.draft(Field::Reply).trim().to_string();
                    if !text.is_empty() {
                        self.st.drafts.insert(Field::Reply, TextBox::default());
                        self.send_message(to, text);
                    }
                }
            }
        }
        self.dirty |= topic::VIEW | topic::NOTES;
    }
    /// Nobody looks at the page for it any more.
    pub fn stop_meeting(&mut self) {
        let p = &mut self.st.phone;
        if std::mem::take(&mut p.meeting) {
            (p.pairing, p.pin, p.near) = (false, None, vec![]);
            p.say(Cmd::Meet(false));
            self.dirty |= topic::VIEW;
        }
    }

    pub fn open_messages(&mut self) {
        self.st.drafts.insert(Field::Talks, TextBox::default());
        let p = &self.st.phone;
        self.set_field(Some(if p.who.is_some() { Field::Reply } else { Field::Talks }));
        if self.st.phone.people.is_empty() {
            self.st.phone.say(Cmd::Contacts);
        }
        self.ask_messages();
    }
    pub fn ask_messages(&mut self) {
        let p = &mut self.st.phone;
        if p.place == Place::Here && !p.loading {
            p.loading = true;
            p.say(Cmd::Messages);
        }
        self.dirty |= topic::NOTES;
    }
    /// Fetch the rest of the long ones that are being looked at.
    fn read_whole(&mut self) {
        let p = &mut self.st.phone;
        let Some(who) = p.who.clone() else { return };
        let cut = |m: &&Message| !m.handle.is_empty() && (m.text.is_empty() || m.text.len() >= 200);
        let want: Vec<String> = p.said(&who).into_iter().rev().take(40).filter(cut).map(|m| m.handle.clone()).filter(|h| !p.texts.contains_key(h)).collect();
        for h in want {
            p.texts.insert(h.clone(), String::new());
            p.say(Cmd::Text(h));
        }
    }
    pub fn send_message(&mut self, to: String, text: String) {
        let p = &mut self.st.phone;
        p.unsent = false;
        p.sending.push(Message { who: to.clone(), text: text.clone(), at: util::local_now(), mine: true, read: true, ..Default::default() });
        p.say(Cmd::Send { to, text });
        self.dirty |= topic::NOTES;
    }

    /// A click on a notification of the phone. `false`: the same app is on the computer, or there is nothing to show.
    pub fn open_note(&mut self, n: &Note) -> bool {
        if n.aumid == SMS && self.st.cfg.phone.messages {
            self.dismiss(n.id);
            let p = &mut self.st.phone;
            let who = p.talks.iter().map(|t| &t.who).find(|w| p.person(w) == n.title || same(w, &n.title)).cloned();
            p.who = who.or_else(|| p.people.iter().find(|c| c.name == n.title).and_then(|c| c.ways.first().cloned()));
            self.open(What::Messages, None, None);
            return true;
        }
        // What is only on the phone cannot be opened from here.
        let there = self.st.sender(n).starts_with(APP);
        if there {
            self.st.toast = None;
            self.dirty |= topic::NOTES;
        }
        there
    }
    /// It is dealt with, so it goes on the phone as well.
    pub fn put_away(&mut self, id: u32) {
        self.st.phone.say(Cmd::Act { uid: id & !HIGH, yes: false });
    }
}

/// A phone with something in it, for pictures and tests.
pub fn sample(st: &mut State) {
    st.cfg.phone.on = true;
    let now = st.now;
    let m = |who: &str, ago: i64, mine: bool, text: &str| Message {
        handle: format!("{who}{ago}"),
        who: who.into(),
        name: String::new(),
        text: text.into(),
        at: now - ago * 60,
        mine,
        read: mine || ago > 30,
    };
    let all = [
        m("+1 555 010 2030", 190, false, "Did you book the cabin already?"),
        m("+1 555 010 2030", 188, true, "Yes! Two nights, from Friday."),
        m("+1 555 010 2030", 187, true, "It has a sauna 🔥"),
        m("+1 555 010 2030", 21, false, "Perfect. I bring the coffee and the good map, you bring the speaker. We should leave before four, the road over the pass closes at six."),
        m("+1 555 010 2030", 20, false, "Deal?"),
        m("+1 555 010 2030", 18, true, "Deal."),
        m("+1 555 010 7711", 52, false, "The key is under the blue pot"),
        m("Bank", 400, false, "Your statement for November is ready."),
        m("sam@example.com", 1700, true, "See you on Monday"),
        m("+1 555 010 4242", 9000, false, "Thanks again for the lift!"),
    ];
    let c = |name: &str, way: &str| Contact { name: name.into(), ways: vec![way.into()] };
    st.phone = Mobile {
        place: Place::Here,
        name: "iPhone".into(),
        battery: Some(84),
        talks: map::talks(&all),
        people: vec![
            c("Mia Hansen", "+1 555 010 2030"),
            c("Noah Miller", "+1 555 010 7711"),
            c("Sam Ortiz", "sam@example.com"),
            c("Emil Berg", "+1 555 010 4242"),
            c("Camille Roy", "+1 555 010 9000"),
        ],
        who: Some("+1 555 010 2030".into()),
        ..Default::default()
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(who: &str, text: &str, mine: bool) -> Message {
        Message { who: who.into(), text: text.into(), mine, ..Default::default() }
    }
    #[test]
    fn people_and_numbers_are_found() {
        let mut p = Mobile { talks: map::talks(&[m("+48601234567", "Hi", false), m("Bank", "Code", false)]), ..Default::default() };
        p.people = vec![Contact { name: "Zoë".into(), ways: vec!["601 234 567".into(), "zoe@example.com".into()] }];
        assert_eq!((p.person("+48601234567").as_str(), p.person("Bank").as_str()), ("Zoë", "Bank"));
        let who = |s: &str| p.found(s).into_iter().map(|f| f.0).collect::<Vec<_>>();
        assert_eq!(who("").len(), 2);
        assert_eq!(who("zoë"), ["+48601234567", "zoe@example.com"]);
        assert_eq!(who("500 100"), ["500 100"]);
        assert!(who("nobody").is_empty());
        p.sending.push(m("601234567", "Later", true));
        assert_eq!(p.said("+48601234567").len(), 2);
    }
    #[test]
    fn a_notification_of_the_phone_is_one_like_any_other() {
        let n = note(
            &Notice { uid: 7, app: "com.apple.MobileSMS".into(), name: "Messages".into(), title: "Zoë".into(), subtitle: "Trip".into(), body: "Hi".into(), at: Some(7200), ..Default::default() },
            3600,
        );
        assert_eq!((n.id, n.at, n.body.as_str(), n.aumid.as_str()), (HIGH | 7, 3600, "Trip\nHi", SMS));
        assert!(is(&n));
    }
}
