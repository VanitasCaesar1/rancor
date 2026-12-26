//! The Apple Media Service: what plays on the phone, and how to steer it.
//! https://developer.apple.com/library/archive/documentation/CoreBluetooth/Reference/AppleMediaService_Reference/
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Do {
    Play = 0,
    Pause = 1,
    Toggle = 2,
    Next = 3,
    Prev = 4,
    Louder = 5,
    Quieter = 6,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// The app that plays, in the language of the phone.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub rate: f64,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub volume: Option<f32>,
    pub at: Instant,
    can: u16,
}
impl Default for Player {
    fn default() -> Self {
        Player {
            app: String::new(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            playing: false,
            rate: 1.0,
            position: 0.0,
            duration: 0.0,
            volume: None,
            at: Instant::now(),
            can: 0,
        }
    }
}
/// What is to be written to `Entity Update` to be told about everything we show.
pub const WANTED: [&[u8]; 2] = [&[0, 0, 1, 2], &[2, 0, 1, 2, 3]];

impl Player {
    pub fn is_there(&self) -> bool {
        !self.title.is_empty()
    }
    pub fn can(&self, d: Do) -> bool {
        self.can & 1 << d as u8 != 0
    }
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() * self.rate } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
    /// The commands that work at the moment.
    pub fn commands(&mut self, b: &[u8]) {
        self.can = b.iter().filter(|c| **c < 14).fold(0, |n, c| n | 1 << c);
    }
    /// Something changed. Returns what has to be asked for in full because it was too long.
    pub fn update(&mut self, b: &[u8]) -> Option<[u8; 2]> {
        let [entity, attribute, flags, text @ ..] = b else { return None };
        self.set(*entity, *attribute, &String::from_utf8_lossy(text));
        (flags & 1 != 0).then_some([*entity, *attribute])
    }
    pub fn set(&mut self, entity: u8, attribute: u8, s: &str) {
        let number = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        // Cut in the middle of a letter, it ends with a sign that says so.
        let text = s.trim_end_matches('\u{fffd}').to_string();
        match (entity, attribute) {
            (0, 0) => self.app = text,
            (0, 1) => {
                let mut p = s.split(',');
                let state = p.next().unwrap_or_default();
                self.playing = state == "1";
                self.rate = p.next().and_then(number).unwrap_or(1.0);
                self.position = p.next().and_then(number).unwrap_or(0.0).max(0.0);
                self.at = Instant::now();
            }
            (0, 2) => self.volume = number(s).map(|v| v.clamp(0.0, 1.0) as f32),
            (2, 0) => self.artist = text,
            (2, 1) => self.album = text,
            (2, 2) => self.title = text,
            (2, 3) => self.duration = number(s).unwrap_or(0.0).max(0.0),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_song_plays() {
        let mut p = Player::default();
        assert!(!p.is_there());
        assert_eq!(p.update(b"\x02\x02\x00Northern Lights"), None);
        assert_eq!(p.update(b"\x02\x00\x01A very long na\xc5"), Some([2, 0]));
        assert_eq!(p.artist, "A very long na");
        p.set(2, 0, "A very long name");
        p.update(b"\x02\x03\x00215.4");
        p.update(b"\x00\x01\x001,1.0,83.25");
        p.update(b"\x00\x02\x000.5");
        p.update(b"\x00\x00\x00Music");
        p.commands(&[0, 1, 2, 3, 200]);
        assert!(p.is_there() && p.playing && p.now() >= 83.25 && p.now() < 84.0);
        assert_eq!((p.duration, p.volume, p.app.as_str()), (215.4, Some(0.5), "Music"));
        assert!(p.can(Do::Next) && !p.can(Do::Prev));
        // Nothing plays any more: all of it comes empty.
        for a in 0..3 {
            p.update(&[2, a, 0]);
        }
        p.update(b"\x00\x01\x00");
        assert!(!p.is_there() && !p.playing);
        for b in [&[][..], &[0], &[0, 1], &[9, 9, 9, 9]] {
            p.update(b);
        }
    }
}
