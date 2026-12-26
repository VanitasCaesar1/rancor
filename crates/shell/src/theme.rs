//! Themes: everything about how the computer looks and sounds, under one name. And what the lock screen is told.
use crate::app::{file, App};
use crate::views::bar::{degrees, sky_glyph, utc};
use crate::views::topic;
use rancor_core::config::{Dress, Theme};
use rancor_core::date::Date;
use rancor_core::i18n::tr;
use rancor_core::store::{self, Glance};
use rancor_core::sun;
use rancor_platform::system::{self, Do};
use rancor_platform::wallpaper::{self, Picture};
use rancor_platform::{dress, saver, util};

/// How many appointments the lock screen has to know: it shows one, and looks here again every minute.
const SOON: usize = 12;

impl App {
    /// Tell the lock screen what there is, if that changed. It has nobody else to ask.
    pub fn glance(&mut self) {
        let st = &self.st;
        let l = &st.cfg.lock;
        if self.run.trial {
            return;
        }
        if !l.on {
            // Nothing about the day lies around for no reason.
            if self.told.take().is_none_or(|g| g != Glance::default()) {
                let _ = std::fs::remove_file(file("glance.json"));
                self.told = Some(Glance::default());
            }
            return;
        }
        let town = st.cfg.weather.town.as_ref().map(|t| t.name.clone()).unwrap_or_default();
        let weather = st.weather.as_ref().filter(|_| l.weather).map(|w| (sky_glyph(w.sky, w.day).to_string(), degrees(st, w.temp), town));
        let mut events = vec![];
        if l.agenda {
            let today = Date::of(st.now);
            for e in [today, today.add(1)].into_iter().flat_map(|d| st.agenda(d)) {
                // Over, or on both days.
                if e.1.max(e.0 + 900) > st.now && !events.iter().any(|x: &(i64, i64, String, String)| (x.0, x.1, &x.2) == (e.0, e.1, &e.2)) {
                    events.push((e.0, e.1, e.2, e.3));
                }
            }
            events.truncate(SOON);
        }
        let g = Glance { weather, events };
        if self.told.as_ref() != Some(&g) {
            let _ = store::save(&file("glance.json"), &g);
            self.told = Some(g);
        }
    }

    /// The picture of the sign-in screen: like the desktop, or what it was.
    pub fn sign_in(&self) {
        if self.run.trial || self.run.hands_off {
            return;
        }
        let on = self.st.cfg.lock.picture;
        let (x, y) = self.middle();
        util::thread("sign-in picture", move || {
            if !on {
                saver::picture::back();
            } else if let Picture::File(p) = wallpaper::current(x, y) {
                saver::picture::follow(&p);
            }
        });
    }

    /// Look like that, everywhere.
    pub fn wear(&mut self, d: &Dress) {
        let to = d.clone();
        let film = !d.wallpaper.is_empty();
        self.set(move |c| {
            // Who follows Windows gets there with it.
            if c.look.theme != Theme::Auto {
                c.look.theme = if to.dark { Theme::Dark } else { Theme::Light };
            }
            if !to.accent.is_empty() {
                c.look.accent = to.accent;
            }
            if film {
                c.desktop.live.clear();
            }
        });
        self.dirty |= topic::VIEW;
        if self.run.hands_off {
            return;
        }
        self.st.sys.dark_apps = d.dark;
        let (d, link) = (d.clone(), self.link.clone());
        util::thread("theme", move || {
            if !d.wallpaper.is_empty() && std::path::Path::new(&d.wallpaper).is_file() {
                wallpaper::set(&d.wallpaper);
            }
            if !d.pointer.is_empty() && dress::pointers().1 != d.pointer {
                dress::set_pointers(&d.pointer);
            }
            if !d.sounds.is_empty() && dress::sounds().1 != d.sounds {
                dress::set_sounds(&d.sounds);
            }
            crate::jobs::system(&link, Some(Do::Dark(d.dark)));
        });
    }
    /// How it looks now, under a name.
    pub fn keep_dress(&mut self, name: String) {
        let (x, y) = self.middle();
        let picture = match wallpaper::current(x, y) {
            Picture::File(p) => p,
            _ => String::new(),
        };
        let look = system::look();
        let d = Dress { name, dark: look.dark_apps, wallpaper: picture, accent: self.st.cfg.look.accent.clone(), pointer: look.pointers.1, sounds: look.sounds.1 };
        self.say(tr("The theme is kept"), &d.name);
        self.set(|c| match c.themes.kept.iter_mut().find(|k| k.name == d.name) {
            Some(k) => *k = d,
            None => c.themes.kept.push(d),
        });
    }
    /// One for the day and one for the night. Whoever chooses another in between keeps it until the next change.
    pub fn sun(&mut self) {
        let t = &self.st.cfg.themes;
        if !t.sun || self.run.trial {
            return;
        }
        let place = self.st.cfg.weather.town.as_ref().map(|t| (t.lat, t.lon));
        let up = sun::up(utc(&self.st), self.st.now, place);
        let now = if up { "day" } else { "night" };
        if t.worn == now {
            return;
        }
        let d = t.at(up);
        self.set(|c| c.themes.worn = now.into());
        self.wear(&d);
    }
    fn middle(&self) -> (i32, i32) {
        self.screens.first().map_or((0, 0), |s| (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2))
    }
}
