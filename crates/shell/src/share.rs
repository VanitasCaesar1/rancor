//! Files and texts between this computer and a phone, over the net at home: what is laid out for it, and what came.
use crate::app::App;
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use rancor_core::qr::Code;
use rancor_core::share::Offer;
use rancor_core::stash::StashKind;
use rancor_platform as os;
use rancor_platform::clipboard::{self, Clip};
use rancor_platform::share::{secret, Event, Share};
use std::collections::HashSet;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Hand {
    /// What is on the clipboard.
    Clipboard,
    /// Something from the shelf.
    Kept(u64),
    /// Take this one back, or all of them.
    Back(Option<u32>),
    /// The old address stops working.
    Fresh,
}
#[derive(Default)]
pub struct Shared {
    link: Option<Share>,
    pub offers: Vec<Offer>,
    /// Those the phone has.
    pub got: HashSet<u32>,
    pub text: Option<String>,
    pub address: Option<String>,
    pub code: Option<Code>,
    /// Windows does not know this net as one at home.
    pub public: bool,
    /// Windows did not let it.
    pub failed: bool,
    seen: Option<Instant>,
}
impl Shared {
    /// Does a phone have the page open?
    pub fn open(&self) -> bool {
        self.seen.is_some_and(|t| t.elapsed() < Duration::from_secs(40))
    }
    fn at(&mut self, address: Option<String>) {
        self.code = address.as_deref().and_then(Code::of);
        self.address = address;
    }
}
/// The largest picture in the icon of the program, for the home screen.
fn icon() -> &'static [u8] {
    let b: &'static [u8] = include_bytes!("../res/rancor.ico");
    let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    let n = u16::from_le_bytes([b[4], b[5]]) as usize;
    let all = (0..n).filter_map(|i| b.get(word(6 + i * 16 + 12)..)?.get(..word(6 + i * 16 + 8)));
    all.filter(|p| p.starts_with(b"\x89PNG")).max_by_key(|p| p.len()).unwrap_or(&[])
}
fn computer() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
}

impl App {
    pub fn share_changed(&mut self) {
        let on = self.st.cfg.share.on;
        if on && self.st.cfg.share.key.len() < 16 {
            // This comes back here with a secret.
            return self.set(|c| c.share.key = secret());
        }
        self.st.shared = Shared::default();
        if !on && self.st.room == Room::Phone {
            self.st.room = Room::Home;
        }
        // An automatic check opens nothing to the net.
        if on && !self.run.hands_off {
            let dir = self.st.folder(rancor_core::config::DOWNLOADS);
            match Share::start(&self.st.cfg.share.key, &computer(), dir.as_ref(), icon(), true, self.link.post(Msg::Share)) {
                Ok(s) => self.st.shared.link = Some(s),
                Err(_) => self.st.shared.failed = true,
            }
            self.share_look();
        }
        self.dirty |= topic::VIEW;
    }
    /// The address is another one in another net.
    pub fn share_look(&self) {
        if let Some(l) = &self.st.shared.link {
            l.look();
        }
    }
    pub fn share(&mut self, e: Event) {
        let s = &mut self.st.shared;
        if s.link.is_none() {
            return;
        }
        match e {
            Event::Seen => {
                let new = !s.open();
                s.seen = Some(Instant::now());
                if !new {
                    return;
                }
            }
            Event::Place(address, public) => {
                if (&s.address, s.public) == (&address, public) {
                    return;
                }
                s.public = public;
                s.at(address);
            }
            Event::Fetched(id) => {
                s.got.insert(id);
            }
            Event::Came(path) => self.flash(Flash::Loaded(path), 4500),
            Event::Text(t) => {
                let t = t.trim().to_string();
                if !t.is_empty() && self.copy(&t) {
                    self.flash(Flash::Written(t), 4500);
                }
            }
        }
        self.dirty |= topic::VIEW;
    }
    pub fn hand_over(&mut self, files: &[String]) {
        let s = &mut self.st.shared;
        if let Some(l) = &s.link {
            s.offers = l.offer(files);
            self.dirty |= topic::VIEW;
        }
    }
    fn lay_text(&mut self, t: Option<String>) {
        let s = &mut self.st.shared;
        if let Some(l) = &s.link {
            l.text(t.clone());
            s.text = t;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn hand(&mut self, h: Hand) {
        match h {
            Hand::Clipboard => match clipboard::read(self.link_host()) {
                Some(Clip::Text(t)) if !t.trim().is_empty() => self.lay_text(Some(t)),
                Some(Clip::Files(f)) => self.hand_over(&f),
                Some(Clip::Png(b)) => {
                    // A picture becomes a file, as the page has nothing else for it.
                    let path = os::util::data_dir().join("phone").join(format!("{} {}.png", rancor_core::i18n::tr("Picture"), os::util::now()));
                    let _ = path.parent().map(std::fs::create_dir_all);
                    if std::fs::write(&path, b).is_ok() {
                        self.hand_over(&[path.to_string_lossy().into_owned()]);
                    }
                }
                _ => {}
            },
            Hand::Kept(id) => match self.st.stash.items.iter().find(|i| i.id == id).map(|i| i.kind.clone()) {
                Some(StashKind::Files(f)) => self.hand_over(&f),
                Some(StashKind::Image(p)) => self.hand_over(&[p]),
                Some(StashKind::Text(t) | StashKind::Code { code: t, .. }) => self.lay_text(Some(t)),
                _ => {}
            },
            Hand::Back(id) => {
                let s = &mut self.st.shared;
                let Some(l) = &s.link else { return };
                l.take_back(id);
                s.offers = l.offers();
                if id.is_none() {
                    self.lay_text(None);
                }
                self.dirty |= topic::VIEW;
            }
            Hand::Fresh => self.set(|c| c.share.key = secret()),
        }
    }
}
/// For pictures of it.
pub fn sample(st: &mut State, files: bool) {
    st.cfg.share.on = true;
    let s = &mut st.shared;
    s.at(Some("http://192.168.1.20:47811/Fq3xLw0vT9bYc7RkZs2HnA1d/".into()));
    if files {
        s.offers = [("Holiday.mp4", 148_000_000), ("Report.pdf", 3_200_000), ("Notes.txt", 2_100)].iter().zip(1..).map(|((n, size), id)| Offer { id, path: format!("C:\\{n}"), size: *size }).collect();
        s.got.insert(2);
        s.seen = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn there_is_a_picture_for_the_home_screen() {
        assert!(super::icon().len() > 1000);
    }
}
