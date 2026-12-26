//! The program: one thread that waits, hears what happened, changes the state and repaints
//! what the change touched. Between events it sleeps.
use crate::icons::FACE;
use crate::intro::{self, Intro};
use crate::jobs::{self, Link, Loader, Msg};
use crate::overlay::{in_the_middle, Ground, Overlay, Panel, Scene, Shown, Side, Slot};
use crate::state::*;
use crate::surface::{Place, Poke, LEAP};
use crate::update::Answer;
use crate::views::topic;
use crate::win::{self, Call, Ev};
use rancor_compose::{Bitmap, Gfx};
use rancor_core::agents::{Agent, Phase};
use rancor_core::color::{Color, Palette};
use rancor_core::config::{Agents, Config, Corners, Edge, Glass, Hide, Island, Lang, Live, MotionSpeed, MotionStyle, Piece, Seat, Sides, Theme};
use rancor_core::edit::TextBox;
use rancor_core::gesture::Sign;
use rancor_core::i18n::tr;
use rancor_core::release::{Memory, News, Version};
use rancor_core::stash::StashKind;
use rancor_core::store::{self, KeptTimer};
use rancor_core::tiling::{self, Arrangement};
use rancor_core::usage::{self, Turn};
use rancor_core::{rect, Rect};
use rancor_motion::{Motion, Speed, Style};
use rancor_platform as os;
use rancor_platform::{arrange, audio, frames, keys, lights, media, net, notify, pad, power, taskbar, tray, util, wheel, wins};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Things that happen at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// The order of the windows on the desktop.
    Low,
    /// The pointer has rested on a line of a menu: what is behind it comes out, or what came out of another goes.
    Fly,
    /// What was opened gets the keyboard. Windows takes several frames for that, so it is shown first.
    Keyboard,
    Minute,
    Second,
    Stats,
    /// Something the pill shows has run out.
    Pill,
    /// How far are the downloads?
    Loads,
    Windows,
    /// Is anything covering a screen?
    Look,
    Cover,
    /// Tell Windows what the bar needs of the screen now.
    Reserve,
    Tip,
    /// The pointer left a preview.
    Unhover,
    /// Nothing has come of what was started.
    Passing,
    /// Put what was chosen where the user was writing.
    Paste,
    /// The picture of a screenshot reaches the pill.
    Land,
    /// What is being dragged hangs straight again.
    Level,
    Reveal,
    /// Is the pointer still at the bar that came out for it?
    Near,
    /// Is the window on the pointer still wanted there?
    Haul,
    /// Icons of what is being started hop again.
    Hop,
    /// Which apps go on without a window?
    Background,
    /// Something has changed in the folders of the dock.
    Shelves,
    /// The button is held down on something in the dock.
    Hold,
    /// What is dragged over something in the dock wants to get further there.
    Spring,
    /// Files waited between two things in the dock: they make room.
    Gap,
    /// Papers on their way out of a folder in the dock.
    Peek,
    Switcher,
    /// The name stands, now for the questions.
    Welcome,
    /// Nothing is left to be seen of the first run.
    Curtain,
    /// The windows are back at their places.
    Mission,
    /// A second until a picture of the screen is taken.
    Snap,
    /// Pictures have arrived.
    Icons,
    /// The pointer has rested on a result.
    Aim,
    Files,
    Towns,
    /// A song has been playing for a moment: what are its words?
    Song,
    /// The next line of it.
    Line,
    /// Something to listen with has connected; its battery can be asked by now.
    Phones,
    Rescan,
    Weather,
    Calendars,
    Github,
    Limits,
    Agents,
    /// The phone has new messages by now.
    Talks,
    /// Is there a new version?
    Update,
    /// What an update has left behind can go.
    Clean,
    Save,
    Restyle,
    Display,
    Trim,
    /// The second click of a double click on a tray icon did not come.
    TrayClick,
    /// Nobody has said that the new resolution can be seen.
    Revert,
}

/// After this many failures the taskbar comes back while we keep trying.
const GIVE_BACK: u32 = 3;
/// How long a login code is offered.
const CODE: Duration = Duration::from_secs(45);
/// How often to look for a new version, in milliseconds.
const LOOK: u64 = 6 * 60 * 60_000;

/// What must be written to disk.
#[derive(Default)]
pub struct Unsaved {
    pub config: bool,
    pub todos: bool,
    pub own: bool,
    pub stash: bool,
    pub screen: bool,
    pub dock: bool,
    pub layouts: bool,
    pub emoji: bool,
}

/// Something is being started. Until its window comes, the keyboard stays where it was, and that may be
/// with us. Windows lets the new window have it only sometimes: not after the next key, and that is
/// already the release of Enter; and not if a program hands the work to a copy that is running, as browsers do.
struct Passing {
    /// Who had the keyboard at the start, and who gets it back if nothing comes.
    holder: isize,
    before: isize,
    /// The windows that were open then.
    known: Vec<isize>,
}

pub struct Services {
    pub audio: Sender<audio::Cmd>,
    pub media: Sender<media::Cmd>,
    pub net: Sender<net::Cmd>,
    pub notes: Sender<notify::Cmd>,
    pub light: Sender<power::Cmd>,
    pub stats: Sender<jobs::Measure>,
    pub clips: Sender<()>,
    /// Started when it is wanted for the first time.
    pub desks: Option<Sender<os::desks::Cmd>>,
    pub loader: Loader,
}

/// How it was started.
#[derive(Clone, Copy, Default)]
pub struct Run {
    /// Beside the Windows taskbar: no keys taken, nothing hidden.
    pub trial: bool,
    /// Never take the keyboard; for automatic checks.
    pub hands_off: bool,
    /// Such a check that does have a pointer.
    pub pointer: bool,
    /// Only on these screens: the first is bit 0. None of them means whatever the settings say.
    pub screens: u32,
}

pub struct App {
    pub gfx: Rc<Gfx>,
    pub st: State,
    pub motion: Motion,
    pub run: Run,
    pub link: Link,
    rx: Receiver<Msg>,
    pub host: isize,
    pub to: Services,
    pub screens: Vec<Overlay>,
    pub shown: Shown,
    pub mission: Option<crate::mission::Mission>,
    /// A picture of the screen is being taken, or will be when the seconds are over.
    pub snap: Option<crate::snap::Snap>,
    pub count: Option<crate::snap::Count>,
    /// The last box, and its screen.
    pub snap_last: Option<(isize, Rect)>,
    pub snap_mode_next: rancor_core::snap::Mode,
    pub desks: os::desks::Desks,
    pub dirty: u32,
    timers: Vec<(Tick, Instant)>,
    pub unsaved: Unsaved,
    lister: wins::Lister,
    /// Places for windows that are still to come, for how long, and those that are not meant.
    seats: Vec<(tiling::Seat, Instant)>,
    seated: Vec<isize>,
    walls: HashMap<isize, Rc<Bitmap>>,
    /// How full each limit was at the last look: account, limit, length.
    /// Tell when something changes in the folders of the dock, and those where it did.
    watches: HashMap<String, os::folder::Watch>,
    /// The folder for downloads; how large what is on its way there was, and whether it has been looked at once.
    incoming: Option<os::folder::Watch>,
    seen: HashMap<String, u64>,
    incoming_ready: bool,
    moved: Vec<String>,
    used_up: HashMap<(String, String, i64), f32>,
    /// When T3 Code last wrote something.
    agents_at: Option<(u64, std::time::SystemTime)>,
    // The pointer and the keyboard.
    pub hover: Option<(isize, Slot, Option<Place>)>,
    /// Where it is, on which input window.
    pub pointer: Option<(isize, f32, f32)>,
    /// The result pointed at, and where the pointer was.
    pub aim: Option<(usize, f32, f32)>,
    /// Where the last event had it, on the desktop.
    pub last: (i32, i32),
    /// The corner of the screen the pointer is in.
    pub corner: Option<usize>,
    /// Parts of a wheel step not used yet.
    pub turned: i32,
    pub grab: crate::input::Grab,
    /// Where in the dock something from another program is going to be dropped.
    pub over: Option<crate::input::Over>,
    /// What has just appeared among the sound devices, and how often its battery will still be asked for.
    phones: Option<(String, u8)>,
    pub focus_tray: bool,
    /// Which menu of a program was asked for, where it goes, and the line it comes out of.
    pub asked: Option<(Menu, isize, Rect)>,
    /// What is to come out of the menu, if anything, once the pointer rests: the line it is on.
    pub fly: Option<(Slot, Option<(Menu, Rect)>)>,
    /// The keyboard goes to what came out as soon as it is there.
    pub enter_sub: bool,
    pub focus: Option<(isize, Slot, Place)>,
    /// The panel was opened by pointing, so it leaves with the pointer and never takes the keyboard.
    pub soft: bool,
    /// Whose keyboard it was before a panel took it.
    pub before: isize,
    active: bool,
    passing: Option<Passing>,
    // The world outside.
    /// Screens covered by something that is full screen, and those where a window reaches the bar.
    pub covered: Vec<isize>,
    reached: Vec<isize>,
    /// The screen where the pointer called the bar back.
    pub revealed: Option<isize>,
    /// Since when the pointer is no longer there.
    strayed: Option<Instant>,
    pub game: bool,
    visible: bool,
    listening: bool,
    /// The network service was told whether its switches are on show.
    switches: Option<bool>,
    used: (String, i64),
    /// The last notification shown, and when.
    said: (String, Instant),
    /// How many times in a row the screens could not be set up.
    failed: u32,
    /// How the desktop was last asked to be.
    desk: Option<rancor_core::config::Asked>,
    /// The window of ours the pointer is over.
    pub under: isize,
    /// How often the order of the windows on the desktop is looked at again, and whether the widgets can be seen.
    low: (u8, bool),
    /// What the lock screen knows.
    pub told: Option<rancor_core::store::Glance>,
    /// The graphics are not made for a lot of blurring.
    modest: bool,
    pub tray_click: Option<(usize, Instant)>,
    /// Apps being started, how many windows each had before, and how many hops are left.
    starting: Vec<(String, usize, u32)>,
    pub switch_all: Vec<isize>,
    // What was copied; see `clips`.
    pub pasting: Option<crate::clips::Pasting>,
    pub flight: Option<crate::clips::Flight>,
    /// Whether the camera is on, or about to be.
    looks: bool,
    /// When the last screenshot was offered.
    pub shot_at: Option<Instant>,
    /// The last version of a screenshot that is being drawn on.
    pub sketch: Option<u64>,
    /// What is being dragged into another program.
    pub taking: Option<crate::clips::Taking>,
    /// Bring what is selected into view after the next painting.
    pub reveal: bool,
    apps_at: Option<Instant>,
    /// About updates, from one run to the next.
    memory: Memory,
    /// What lies behind the welcome.
    intro: Option<Intro>,
    quit: bool,
}

pub fn file(name: &str) -> PathBuf {
    util::data_dir().join(name)
}

/// How near the edge, in pixels, calls for the bar.
pub const AT_EDGE: i32 = 2;
/// How long the pointer may be elsewhere before the bar goes away again.
const GRACE: Duration = Duration::from_millis(220);

impl App {
    pub fn new(run: Run) -> Result<App> {
        let _ = std::fs::create_dir_all(util::data_dir());
        let cfg = Config::load(&file("config.toml"));
        let look = util::system_look();
        win::register()?;
        let host = win::host()?;
        let (link, rx) = Link::new(host);
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, look);
        st.user = util::user_name();
        st.todos = store::load(&file("todos.json"));
        st.own = store::load(&file("events.json"));
        st.stash = store::load(&file("stash.json"));
        st.screen = store::load(&file("screen.json"));
        st.lately = store::load(&file("dock.json"));
        st.layouts = store::load(&file("layouts.json"));
        st.emoji.recent = store::load(&file("emoji.json"));
        st.battery = power::battery();
        st.claude_ready = crate::install::claude_ready();
        st.autostart = crate::install::autostart();
        let to = Services {
            audio: audio::start(link.post(Msg::Sound)),
            media: media::start(link.post(Msg::Track)),
            net: net::start(link.post(Msg::Net)),
            notes: notify::start(link.post(Msg::Notes)),
            light: power::brightness(link.post(Msg::Screens)),
            stats: jobs::stats(&link),
            clips: jobs::clips(&link),
            desks: None,
            loader: Loader::new(&link),
        };
        let mut a = App {
            gfx,
            st,
            motion: Motion::default(),
            run,
            link,
            rx,
            host,
            to,
            screens: vec![],
            shown: Shown::default(),
            mission: None,
            snap: None,
            count: None,
            snap_last: None,
            snap_mode_next: Default::default(),
            desks: Default::default(),
            dirty: topic::ALL,
            timers: vec![],
            unsaved: Unsaved::default(),
            lister: wins::Lister::default(),
            seats: vec![],
            seated: vec![],
            walls: HashMap::new(),
            watches: HashMap::new(),
            looks: false,
            incoming: None,
            seen: HashMap::new(),
            incoming_ready: false,
            moved: vec![],
            used_up: HashMap::new(),
            agents_at: None,
            hover: None,
            pointer: None,
            aim: None,
            last: (0, 0),
            corner: None,
            turned: 0,
            grab: crate::input::Grab::None,
            over: None,
            phones: None,
            focus_tray: false,
            asked: None,
            fly: None,
            enter_sub: false,
            focus: None,
            soft: false,
            before: 0,
            passing: None,
            active: false,
            covered: vec![],
            reached: vec![],
            revealed: None,
            strayed: None,
            game: false,
            visible: true,
            listening: false,
            switches: None,
            used: (String::new(), util::now()),
            said: (String::new(), Instant::now()),
            failed: 0,
            desk: None,
            under: 0,
            low: (0, true),
            told: None,
            modest: false,
            tray_click: None,
            starting: vec![],
            switch_all: vec![],
            pasting: None,
            flight: None,
            shot_at: None,
            sketch: None,
            taking: None,
            reveal: false,
            apps_at: None,
            memory: store::load(&crate::update::memory_file()),
            intro: None,
            quit: false,
        };
        a.tidy();
        a.look();
        let first = !a.st.cfg.general.welcomed && !run.hands_off;
        if first {
            // Before anything else, so that it is the old taskbar that gets torn, and the new bar arrives behind it.
            a.curtain_up();
            a.linger(if a.motion.reduced { Duration::from_millis(300) } else { intro::COVERED });
        }
        a.windows();
        a.shelve();
        a.watch_loads();
        a.phone_changed(&Default::default());
        if a.st.cfg.share.on {
            a.share_changed();
        }
        a.build()?;
        if first {
            a.restyle();
        }
        a.take_over();
        // Everything else arrives while the bar is already there.
        wins::watch(a.link.post(Msg::Windows));
        os::privacy::watch(a.link.post(Msg::InUse));
        a.refresh_apps();
        a.wallpaper();
        a.power();
        let now = Instant::now();
        for t in [Tick::Minute, Tick::Weather, Tick::Calendars, Tick::Github, Tick::Limits, Tick::Agents, Tick::Look] {
            a.at(t, now);
        }
        // Starting leaves a lot behind that is not needed again.
        a.after(Tick::Trim, 8000);
        a.arrived();
        if first {
            a.after(Tick::Welcome, (intro::NAMED - intro::COVERED).as_millis() as u64);
        }
        Ok(a)
    }

    // The first run.

    /// Put up what lies behind the welcome. Without it there is still the welcome.
    fn curtain_up(&mut self) {
        let Some(m) = self.monitors().into_iter().next() else { return };
        self.cancel(Tick::Curtain);
        self.intro = Intro::new(&self.gfx, &m, self.motion).ok();
        self.look();
        if !self.screens.is_empty() {
            self.restyle();
        }
        if let Some(i) = &self.intro {
            match self.screens.iter().find(|s| s.m.id == m.id) {
                Some(s) => win::under(i.win, s.show),
                None => win::visible(i.win, true),
            }
        }
    }
    /// Let the compositor work for a while before going on.
    fn linger(&self, time: Duration) {
        let end = Instant::now() + time;
        while let Some(rest) = end.checked_duration_since(Instant::now()).filter(|r| !r.is_zero()) {
            unsafe {
                let mut m = MSG::default();
                SetTimer(Some(util::hwnd(self.host)), 1, rest.as_millis() as u32 + 1, None);
                if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                    return;
                }
                DispatchMessageW(&m);
            }
        }
    }
    /// It follows the questions, and goes with them.
    fn curtain(&mut self) {
        let step = match self.panel() {
            Some(What::Welcome(n)) => Some(*n),
            _ => None,
        };
        let waiting = self.waiting(Tick::Welcome);
        let Some(i) = &mut self.intro else { return };
        match step {
            Some(n) => i.at(n),
            None if !waiting && !i.leaving => {
                i.leave();
                self.after(Tick::Curtain, intro::GONE.as_millis() as u64);
                if !self.st.cfg.general.welcomed {
                    self.set(|c| c.general.welcomed = true);
                }
            }
            None => {}
        }
    }

    // Time.

    /// Do this at `when`; an earlier appointment is kept.
    pub fn at(&mut self, t: Tick, when: Instant) {
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    pub fn after(&mut self, t: Tick, ms: u64) {
        self.at(t, Instant::now() + Duration::from_millis(ms));
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    pub fn waiting(&self, t: Tick) -> bool {
        self.timers.iter().any(|x| x.0 == t)
    }

    pub fn main_loop(&mut self) {
        while !self.quit {
            let next = self.settle();
            // The compositor sends what was changed from inside `GetMessageW`. Waiting in any
            // other way, however similar, leaves its changes lying around until something else happens.
            unsafe {
                let mut m = MSG::default();
                let due = next.is_some_and(|t| t <= Instant::now());
                if !due {
                    let ms = next.map_or(60_000, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32 + 1);
                    SetTimer(Some(util::hwnd(self.host)), 1, ms, None);
                    if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                        self.quit = true;
                    }
                    // Without this the key that wakes us up types nothing.
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        self.quit = true;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            while let Some(e) = win::next() {
                self.event(e);
            }
            self.link.awake();
            while let Ok(m) = self.rx.try_recv() {
                self.message(m);
            }
            let now = Instant::now();
            let due: Vec<Tick> = self.timers.iter().filter(|t| t.1 <= now).map(|t| t.0).collect();
            for t in due {
                self.cancel(t);
                self.tick(t);
            }
        }
        self.leave();
    }

    /// Repaint what changed and find out when something happens next.
    fn settle(&mut self) -> Option<Instant> {
        if self.dirty != 0 {
            self.aside();
            let dirty = std::mem::take(&mut self.dirty);
            self.refresh(dirty);
        }
        let now = Instant::now();
        let mut next = None::<Instant>;
        for s in &mut self.screens {
            if let Some(t) = s.tick(&self.st, now) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        jobs::beat(&self.link, self.screens.iter().any(|s| s.restless(now)));
        self.timers.iter().map(|t| t.1).chain(next).min()
    }

    /// The camera is on for as long as somebody looks into the mirror, and not a moment longer.
    fn look_in_the_mirror(&mut self) {
        let open = self.shown.panel.as_ref().is_some_and(|p| p.what == What::Live);
        if !open && self.shown.panel.is_none() {
            self.st.room = Room::Home;
        }
        let on = open && self.st.room == Room::Mirror && !self.st.offered;
        if on == self.looks {
            return;
        }
        self.looks = on;
        self.st.mirror = Mirror::Off;
        if on {
            let link = self.link.clone();
            os::camera::Camera::open(move |c| link.send(Msg::Camera(c)));
        }
    }
    fn refresh(&mut self, mut dirty: u32) {
        self.look_in_the_mirror();
        let menu = |p: &Option<Panel>| if let Some(Panel { what: What::Menu(m), .. }) = p { Some(m.clone()) } else { None };
        let lit = (menu(&self.shown.menu), menu(&self.shown.sub));
        if lit != self.st.lit {
            dirty |= topic::VIEW | if lit.0 != self.st.lit.0 { topic::TITLES } else { 0 };
            self.st.lit = lit;
        }
        let mut failed = false;
        for s in &mut self.screens {
            failed |= s.refresh(&self.st, self.motion, &self.shown, dirty).is_err();
        }
        self.shown.chosen = false;
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        if failed && self.gfx.recover() {
            self.restyle();
            for s in &mut self.screens {
                let _ = s.refresh(&self.st, self.motion, &self.shown, topic::ALL);
            }
        }
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
        if dirty & topic::APPS != 0 {
            self.landings();
        }
        self.take_off();
        if std::mem::take(&mut self.reveal) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal(cx, &what)
                });
            }
        }
        if !wanted.is_empty() {
            self.thin_out();
        }
        for k in wanted {
            // Remember that it is on its way, or it would be asked for with every repaint.
            if self.st.icons.borrow_mut().insert(k.clone(), None).is_none() {
                self.to.loader.load(k);
            }
        }
        self.check_focus();
        self.tell_desk();
        self.demand();
        self.curtain();
        crate::uia::publish(self);
    }

    /// Our desktop has to know what the settings say, and where the widgets are: icons make room for them.
    fn tell_desk(&mut self) {
        if self.run.trial || self.shown.piece.is_some() {
            return;
        }
        let place = |s: &Overlay| {
            let l = s.low.as_ref()?;
            Some(l.all.iter().map(|(_, w)| crate::surface::px(w.rect, s.scale)).map(|r| [r.x as i32, r.y as i32, r.w as i32, r.h as i32]).collect())
        };
        let now = rancor_core::config::Asked { look: self.st.cfg.desktop.clone(), busy: self.screens.iter().find_map(place).unwrap_or_default() };
        if self.desk.as_ref() == Some(&now) {
            return;
        }
        // Nothing to do when it was never there.
        if now.look.on || self.desk.as_ref().is_some_and(|d| d.look.on) {
            crate::files::desktop(&now);
            self.sink();
        }
        self.desk = Some(now);
    }
    /// What is on the desktop goes below all windows again. The news come before Windows has moved its own, so this is
    /// done a few times.
    fn sink(&mut self) {
        if self.screens.iter().any(|s| s.low.is_some()) {
            self.low.0 = 5;
            self.later(Tick::Low, 0);
        }
    }

    /// Start and stop whatever costs something, depending on what is on show.
    fn demand(&mut self) {
        let bar = self.visible && !self.game && self.screens.iter().any(|s| matches!(s.side, Side::Here | Side::Menu));
        let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
            Some(What::Widget(i)) => Some(*i),
            _ => None,
        };
        let measured = |i: &Island| matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network);
        let watched = self.panel() == Some(&What::Activity);
        let stats = watched || widget.is_some_and(|i| measured(&i)) || bar && self.st.cfg.bar.order.iter().any(measured);
        if stats && !self.waiting(Tick::Stats) {
            // Real numbers as soon as possible: the processor's load needs two looks.
            self.after(
                Tick::Stats,
                if self.st.cpu.len() < 2 {
                    250
                } else if widget.is_some() || watched {
                    1000
                } else {
                    2000
                },
            );
        } else if !stats {
            self.cancel(Tick::Stats);
        }
        let switches = matches!(self.shown.panel.as_ref().map(|p| &p.what), Some(What::Quick(_) | What::Settings(Page::Wifi | Page::Bluetooth)));
        if self.switches != Some(switches) {
            self.switches = Some(switches);
            let _ = self.to.net.send(net::Cmd::Watch(switches));
        }
        // The second hand: a running timer, or a song that is being looked at.
        let home = self.shown.panel.as_ref().is_some_and(|p| matches!(p.what, What::Home | What::Centre | What::Live));
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let running = self.st.timer.as_ref().filter(|t| t.paused.is_none()).map(|t| t.left());
        if let Some(left) = running {
            let ms = left.subsec_millis() as u64 + 2;
            self.after(Tick::Second, if ms > 990 || left.is_zero() { 1 } else { ms });
        } else if home && playing {
            self.after(Tick::Second, 1000);
        } else if playing && self.visible && self.st.cfg.desktop.widgets.iter().any(|w| w.piece == Piece::Music) {
            // On the desktop, but only while it is to be seen.
            self.after(Tick::Second, if self.low.1 { 1000 } else { 4000 });
        }
        // What was hidden may come again once it is over.
        let mut hushed = std::mem::take(&mut self.st.hushed);
        hushed.retain(|l| self.st.lasts(*l));
        self.st.hushed = hushed;
        self.st.first = self.st.first.filter(|l| self.st.lasts(*l));
        // When does what the pill shows run out?
        let now = Instant::now();
        let ends = [
            self.st.phones.as_ref().map(|p| p.2),
            self.st.volume_until,
            self.st.toast.as_ref().map(|t| t.until),
            self.st.code.as_ref().map(|c| c.until),
            self.st.shot.map(|s| s.until),
            self.st.flash.as_ref().map(|f| f.1),
            self.st.named,
        ];
        if let Some(t) = ends.into_iter().flatten().filter(|t| *t > now).min() {
            self.cancel(Tick::Pill);
            self.at(Tick::Pill, t);
        }
        let dance = self.visible && !self.game && playing && !self.motion.reduced && self.screens.iter().any(|s| s.has_wave());
        if dance != self.listening {
            self.listening = dance;
            if dance {
                audio::listen(self.link.post(Msg::Levels));
            } else {
                audio::stop_listening();
                for s in &self.screens {
                    s.levels(&[0.0; 5], Duration::from_millis(250));
                }
            }
        }
    }

    fn tick(&mut self, t: Tick) {
        match t {
            Tick::Minute => {
                if self.st.mac() && self.st.cfg.bar.places {
                    let link = self.link.clone();
                    util::thread("bin", move || {
                        link.send(Msg::Bin(util::bin_full()));
                    });
                }
                self.after(Tick::Background, 0);
                self.st.now = util::local_now();
                self.dirty |= topic::CLOCK | topic::AGENDA;
                self.power();
                self.screen_time();
                self.glance();
                self.sun();
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Second => {
                if self.st.timer.as_ref().is_some_and(|t| t.paused.is_none() && t.left().is_zero()) {
                    self.timer_done();
                }
                self.low.1 = self.screens.iter().find_map(|s| s.low.as_ref()).is_some_and(|l| l.seen());
                let open = self.shown.panel.as_ref().is_some_and(|p| matches!(p.what, What::Home | What::Centre | What::Live));
                self.dirty |= topic::TIMER | if open || self.low.1 { topic::MEDIA } else { 0 };
            }
            Tick::Stats => {
                let top = match self.shown.panel.as_ref().map(|p| &p.what) {
                    Some(What::Widget(Island::Memory)) => Some(true),
                    Some(What::Widget(Island::Cpu)) => Some(false),
                    _ => None,
                };
                let disks = top.is_none() && self.shown.panel.is_some() || self.st.cfg.bar.order.contains(&Island::Disk);
                let _ = self.to.stats.send(jobs::Measure { top, disks, all: self.panel() == Some(&What::Activity) });
            }
            Tick::Pill => {
                let now = Instant::now();
                if self.st.toast.as_ref().is_some_and(|t| t.until <= now) {
                    self.st.toast = None;
                }
                if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
                    self.st.code = None;
                    if self.soft && self.panel() == Some(&What::Code) {
                        self.close(false);
                    }
                }
                if self.st.phones.as_ref().is_some_and(|p| p.2 <= now) {
                    self.st.phones = None;
                }
                if self.st.flash.as_ref().is_some_and(|f| f.1 <= now) {
                    self.st.flash = None;
                }
                self.st.named = self.st.named.filter(|t| *t > now);
                self.shot_expires();
                self.dirty |= topic::PILL | topic::NOTES;
            }
            Tick::Loads => jobs::loads(&self.link, self.st.folder(rancor_core::config::DOWNLOADS)),
            Tick::Paste => self.go_on_pasting(),
            Tick::Land => self.land(),
            Tick::Level => self.level(),
            Tick::Windows => {
                self.windows();
                self.mission_windows();
                self.look_around();
            }
            Tick::Mission => self.drop_mission(),
            Tick::Snap => self.snap_tick(),
            Tick::Passing => {
                if let Some(p) = self.passing.take() {
                    let ours = self.screens.iter().any(|s| s.input == p.holder);
                    if ours && wins::foreground() == p.holder && self.shown.panel.is_none() && wins::exists(p.before) {
                        wins::activate(p.before);
                    }
                }
            }
            Tick::Haul => self.haul(),
            Tick::Look => {
                self.look_around();
                self.after(Tick::Look, 2000);
            }
            Tick::Reserve => self.reserve(),
            Tick::Welcome => self.open(What::Welcome(0), None, None),
            Tick::Curtain => {
                self.intro = None;
                self.look();
                self.restyle();
            }
            Tick::Cover => taskbar::cover(),
            Tick::Low => {
                for l in self.screens.iter().filter_map(|s| s.low.as_ref()) {
                    l.lie_down();
                }
                self.low.0 = self.low.0.saturating_sub(1);
                if self.low.0 > 0 {
                    self.after(Tick::Low, [900, 200, 40, 20][self.low.0.min(4) as usize - 1]);
                }
            }
            Tick::Tip => self.show_tip(),
            Tick::Unhover => {
                if self.soft {
                    self.close(false);
                }
            }
            Tick::Reveal => {
                if let Some(s) = self.screens.iter().find(|s| s.side != Side::Here && !self.covered.contains(&s.m.id) && self.depth(s).is_some_and(|d| d <= AT_EDGE)) {
                    self.revealed = Some(s.m.id);
                    self.look_around();
                }
            }
            Tick::Near => self.stray(),
            Tick::Hop => self.hop(),
            Tick::Background => self.background(),
            Tick::Shelves => {
                for dir in std::mem::take(&mut self.moved) {
                    self.shelf(&dir);
                }
            }
            Tick::Hold => self.held(),
            Tick::Spring => self.spring(),
            Tick::Gap => self.make_room(),
            Tick::Peek => self.peeking(),
            Tick::Switcher => self.open_switcher(),
            Tick::Files => {
                let q = self.st.draft(Field::Search).trim().to_string();
                if self.st.cfg.search.files && q.chars().count() >= 2 {
                    jobs::files(&self.link, q);
                }
            }
            Tick::Icons => self.dirty |= topic::ICONS,
            Tick::Aim => self.aimed(),
            Tick::Fly => self.flown(),
            Tick::Towns => {
                let q = self.st.draft(Field::Town).trim().to_string();
                if q.chars().count() >= 2 {
                    jobs::towns(&self.link, &q);
                }
            }
            Tick::Rescan => {
                if matches!(self.panel(), Some(What::Quick(Quick::Wifi | Quick::Bluetooth) | What::Settings(Page::Wifi | Page::Bluetooth))) {
                    let _ = self.to.net.send(net::Cmd::Scan);
                    self.after(Tick::Rescan, 10_000);
                }
            }
            Tick::Weather => {
                if let Some(t) = &self.st.cfg.weather.town {
                    jobs::weather(&self.link, t);
                    self.after(Tick::Weather, 30 * 60_000);
                }
            }
            Tick::Calendars => {
                let urls = self.st.cfg.feeds.calendars.clone();
                if !urls.is_empty() {
                    jobs::calendars(&self.link, urls);
                    self.after(Tick::Calendars, 30 * 60_000);
                }
            }
            Tick::Song => {
                if let (Some(k), Some(t)) = (self.st.song(), &self.st.track) {
                    if !self.st.lyrics.contains_key(&k) {
                        jobs::lyrics(&self.link, k, t);
                    }
                }
            }
            Tick::Line => {
                self.dirty |= topic::MEDIA;
                self.lyrics();
            }
            Tick::Phones => {
                let _ = self.to.net.send(net::Cmd::Devices);
                // The first answer often comes before the battery has said anything.
                if let Some((_, left)) = self.phones.as_mut().filter(|p| p.1 > 0) {
                    *left -= 1;
                    self.after(Tick::Phones, 2500);
                }
            }
            Tick::Github => {
                if !self.st.cfg.feeds.github.is_empty() {
                    jobs::github(&self.link, &self.st.cfg.feeds.github);
                    self.after(Tick::Github, 60 * 60_000);
                }
            }
            Tick::Limits => {
                jobs::limits(&self.link, &self.st.cfg.ai);
                self.after(Tick::Limits, if self.st.cfg.bar.order.contains(&Island::Ai) { 60_000 } else { 600_000 });
            }
            Tick::Agents if self.st.cfg.alerts.agents != Agents::Off => {
                let now = rancor_platform::agents::root().and_then(|r| rancor_platform::agents::stamp(&r));
                if now != self.agents_at {
                    self.agents_at = now;
                    jobs::agents(&self.link);
                }
                self.after(Tick::Agents, 2000);
            }
            Tick::Talks => self.ask_messages(),
            Tick::Agents => {
                (self.agents_at, self.st.agents) = (None, None);
                self.dirty |= topic::APPS | topic::PILL;
            }
            Tick::Update => {
                if rancor_core::release::REPO.is_some() && self.st.cfg.general.updates && !self.st.update.busy() {
                    crate::update::look(&self.link);
                    self.after(Tick::Update, LOOK);
                }
            }
            Tick::Clean if self.st.update.busy() => {}
            Tick::Clean => crate::update::clean(),
            Tick::Save => self.save(),
            Tick::Restyle => {
                self.sharpen();
                self.reserve();
                self.restyle()
            }
            Tick::Display => self.rebuild(),
            Tick::Keyboard => {
                let on = self.shown.menu.as_ref().or(self.shown.panel.as_ref().filter(|_| !self.soft)).map(|p| p.monitor);
                if let Some(h) = on.and_then(|m| self.screen(m)).map(|s| s.input) {
                    win::focus(h);
                }
            }
            Tick::Trim => {
                if self.shown.panel.is_none() {
                    self.thin_out();
                    self.st.wanted.borrow_mut().extend(crate::views::start::pictures(&self.st));
                    self.dirty |= topic::ICONS;
                    self.gfx.trim();
                    util::give_back();
                }
            }
            Tick::TrayClick => self.tray_click = None,
            Tick::Revert => {
                if let Some(id) = self.st.testing.take() {
                    jobs::system(&self.link, Some(os::system::Do::Back(id)));
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }

    // What the system says.

    fn event(&mut self, e: Ev) {
        if self.snap_event(&e) || self.mission_event(&e) {
            return;
        }
        match e {
            Ev::Active(h, on) => {
                if !self.screens.iter().any(|s| s.input == h) {
                    return;
                }
                self.active = on;
                // Clicking anywhere else closes what is open.
                if !on && !self.soft && self.shown.panel.is_some() && !matches!(self.panel(), Some(What::Switcher | What::Welcome(_))) {
                    self.close(false);
                } else if !on {
                    self.show_focus(None);
                    self.close_menu();
                }
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::Clipboard => {
                if self.st.cfg.feeds.clipboard {
                    let _ = self.to.clips.send(());
                }
            }
            Ev::Settings(what) => {
                // SPI_SETDESKWALLPAPER
                if what == 0x14 {
                    self.wallpaper();
                }
                let look = util::system_look();
                if look != self.st.look {
                    self.st.look = look;
                    self.look();
                    self.restyle();
                    self.wallpaper();
                }
                self.after(Tick::Display, 400);
            }
            Ev::Display => self.after(Tick::Display, 400),
            Ev::Resumed => {
                self.after(Tick::Display, 800);
                self.after(Tick::Minute, 0);
                for t in [Tick::Weather, Tick::Calendars, Tick::Github] {
                    self.later(t, 8000);
                }
                let _ = self.to.net.send(net::Cmd::Refresh);
            }
            Ev::Visible(on) => {
                self.screen_time();
                self.visible = on;
                self.dirty |= topic::CLOCK;
            }
            Ev::Power => self.power(),
            Ev::Explorer => {
                // A new taskbar knows nothing about the old one, nor about our strips.
                if !self.run.trial {
                    taskbar::cover_again();
                }
                for s in &mut self.screens {
                    s.forget_strip();
                }
                self.reserve();
                self.sink();
                self.after(Tick::Cover, 1500);
            }
            Ev::Ending => {
                self.screen_time();
                self.save();
            }
            Ev::Call(Call::Quit) => self.quit(),
            Ev::Call(Call::Show) => self.open(What::Settings(Page::General), None, None),
            Ev::Call(Call::Desk) => self.open(What::Settings(Page::Desktop), None, None),
            Ev::Call(Call::Wallpaper) => self.open(What::Settings(Page::Wallpaper), None, None),
            Ev::Call(c) => {
                let live = file("live.txt");
                self.set(|cfg| {
                    let d = &mut cfg.desktop;
                    match c {
                        Call::Stacks => d.stacks ^= true,
                        Call::Small => d.size = 48,
                        Call::Normal => d.size = 64,
                        Call::Large => d.size = 88,
                        Call::Live => d.live = std::fs::read_to_string(&live).unwrap_or_default().trim().into(),
                        _ => {}
                    }
                });
            }
            Ev::Drop(h, files, text, copy) => self.dropped(h, files, text, copy),
            Ev::Drag(h, at) => self.dragged(h, at),
            Ev::Ask(h, n, a) => self.asked(h, n, a),
            e => self.input(e),
        }
    }

    fn shell(&mut self, code: u32, h: isize) {
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        const FLASH: u32 = 0x8006;
        if code == FLASH && self.pass_to(h) {
            return;
        }
        if code == FLASH {
            if h != self.st.active && self.st.attention.insert(h) {
                self.dirty |= topic::APPS;
                if let Some(id) = self.st.owner.get(&h).filter(|_| self.st.cfg.bar.hops).cloned() {
                    self.poke(&id, Poke::Hop(LEAP));
                }
            }
            return;
        }
        // While a picture is taken nothing comes before it, and who was in front stays the one in front.
        if ACTIVATED.contains(&code) && self.snap.is_none() {
            self.activated();
            self.sink();
            for s in &self.screens {
                s.raise();
            }
        }
        self.after(Tick::Windows, 40);
    }
    /// Something is about to be started: its window is to have the keyboard.
    pub fn expect(&mut self) {
        let known = self.st.wins.iter().filter(|w| !w.minimized).map(|w| w.hwnd).collect();
        let holder = wins::foreground();
        self.passing = Some(Passing { holder, before: self.before, known });
        // Started from the bar, the keyboard is with another program, where somebody may go on typing.
        let ours = self.screens.iter().any(|s| s.input == holder);
        self.later(Tick::Passing, if ours { 15_000 } else { 5000 });
        wins::let_forward();
    }
    /// This is the window that was started, or one that wants to come forward and may not.
    fn pass_to(&mut self, h: isize) -> bool {
        let Some(p) = self.passing.take() else { return false };
        self.cancel(Tick::Passing);
        // Somebody else has the keyboard by now, most likely the right one.
        let still = wins::foreground() == p.holder && h != p.holder;
        if still {
            wins::activate(h);
        }
        still
    }
    /// Let the icon of an app feel something, wherever it can be seen.
    pub fn poke(&mut self, id: &str, p: Poke) {
        for s in self.screens.iter_mut().filter(|s| s.side == Side::Here) {
            let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Apps), |cx, s| s.page.poke(cx, id, p));
        }
    }
    /// The icon hops until the app has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        let had = self.open_windows(id);
        self.starting.retain(|s| s.0 != id);
        // An app that is open already may only come to the front.
        self.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.later(Tick::Hop, 0);
    }
    fn open_windows(&self, id: &str) -> usize {
        self.st.tasks.iter().find(|t| t.id == id).map_or(0, |t| t.windows.len())
    }
    fn hop(&mut self) {
        let mut list = std::mem::take(&mut self.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                if self.st.cfg.bar.hops {
                    self.poke(id, Poke::Hop(LEAP));
                }
            }
            on
        });
        self.starting = list;
        let time = self.motion.hop();
        if !self.starting.is_empty() && !time.is_zero() {
            self.after(Tick::Hop, time.as_millis() as u64 + 40);
        }
    }
    /// Another window came to the front.
    fn activated(&mut self) {
        let h = wins::root_owner(wins::foreground());
        if self.screens.iter().any(|s| s.input == h) || h == 0 {
            return;
        }
        if self.st.active != h {
            self.screen_time();
            self.st.active = h;
            self.read_titles();
            self.st.attention.remove(&h);
            self.dirty |= topic::APPS;
        }
        self.used.0 = self.st.owner.get(&h).cloned().unwrap_or_default();
        let id = self.used.0.clone();
        if !id.is_empty() && rancor_core::dock::used(&mut self.st.lately, &id) {
            self.unsaved.dock = true;
            self.after(Tick::Save, 20_000);
        }
    }

    /// Which menus has the window in front?
    pub fn read_titles(&mut self) {
        let v = if self.st.mac() && self.st.front().is_some() { os::menus::titles(self.st.active) } else { vec![] };
        if v != self.st.titles {
            self.st.titles = v;
            self.dirty |= topic::APPS;
        }
    }

    /// Have the words of what is playing, and be back for the next line.
    fn lyrics(&mut self) {
        self.cancel(Tick::Line);
        let Some(k) = self.st.song().filter(|_| self.st.cfg.home.lyrics && self.st.track.as_ref().is_some_and(|t| t.playing)) else { return };
        if !self.st.lyrics.contains_key(&k) {
            // Not for those that are only skipped.
            return self.later(Tick::Song, 1500);
        }
        if let Some(ms) = self.st.next_line() {
            self.after(Tick::Line, ms);
        }
    }

    /// This is what plays now, wherever it does.
    pub fn play(&mut self, t: Option<os::media::Track>) {
        let st = &mut self.st;
        let new = t.as_ref().and_then(|t| t.cover.clone());
        match new {
            Some(p) => {
                if !st.cover.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, &p)) {
                    let tint = rancor_core::color::accent(&p.rgba());
                    st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint));
                }
            }
            None => st.cover = None,
        }
        let song = |t: &Option<os::media::Track>| t.as_ref().filter(|t| t.playing).map(|t| t.title.clone());
        if song(&t).is_some() && song(&t) != song(&st.track) {
            st.named = Some(Instant::now() + crate::views::live::NAMED);
        }
        st.track = t;
        self.dirty |= topic::MEDIA;
        self.lyrics();
    }

    pub fn message(&mut self, m: Msg) {
        let st = &mut self.st;
        match m {
            Msg::Lines(h, v) => self.lines(h, v),
            Msg::Key(k) => self.key(k),
            Msg::Track(t) => {
                st.phone.own = t;
                self.tune();
            }
            Msg::Phone(e) => self.phone(e),
            Msg::Share(e) => self.share(e),
            Msg::Cover(k, p) => {
                st.phone.cover = Some((k, p.map(std::sync::Arc::new)));
                self.tune();
            }
            Msg::Lyrics(song, l) => {
                // Those of the songs before are soon wanted again, those of last week are not.
                if st.lyrics.len() > 40 {
                    st.lyrics.clear();
                }
                st.lyrics.insert(song, l);
                self.dirty |= topic::MEDIA;
                self.lyrics();
            }
            Msg::Levels(v) => {
                st.levels = v;
                for s in self.screens.iter().filter(|s| s.has_wave()) {
                    s.levels(&v, Duration::ZERO);
                }
            }
            Msg::Sound(s) => {
                // While a slider is being dragged it knows better.
                let mine = matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::App(_), ..));
                if !mine && st.sound != s {
                    let new = |d: &&audio::Device| !st.sound.devices.iter().any(|x| x.id == d.id);
                    if let Some(d) = s.devices.iter().find(new).filter(|_| !st.sound.devices.is_empty() && st.cfg.alerts.headphones) {
                        self.phones = Some((d.name.clone(), 2));
                        self.timers.retain(|t| t.0 != Tick::Phones);
                        self.timers.push((Tick::Phones, Instant::now() + Duration::from_millis(1200)));
                    }
                    st.sound = s;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::Net(n) => {
                if let Some((name, _)) = &self.phones {
                    // Windows calls the sound of it `Headphones (Name)`. What has a cable is not in this list.
                    if let Some(d) = n.devices.iter().find(|d| d.connected && name.contains(&d.name)) {
                        if d.battery.is_some() || !self.timers.iter().any(|t| t.0 == Tick::Phones) {
                            st.phones = Some((d.name.clone(), d.battery, Instant::now() + Duration::from_millis(4500)));
                            self.phones = None;
                            self.dirty |= topic::PILL;
                        }
                    }
                }
                if st.net != n {
                    let on = n.bluetooth == Some(true) && st.net.bluetooth != Some(true);
                    st.net = n;
                    if on {
                        st.phone.say(os::phone::Cmd::Retry);
                    }
                    self.dirty |= topic::NET;
                    self.share_look();
                }
            }
            Msg::Screens(v) => {
                if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_), ..)) {
                    st.screens = v;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::InUse(v) => {
                if st.island() && !st.cfg.island.off.contains(&Live::Privacy) {
                    let new = |now: &[String], was: &[String]| now.iter().find(|n| !was.contains(n)).cloned();
                    let who = new(&v.camera, &st.in_use.camera).map(|n| (n, true)).or_else(|| new(&v.microphone, &st.in_use.microphone).map(|n| (n, false)));
                    // Our own mirror is no news.
                    if let Some((who, camera)) = who.filter(|w| !(w.1 && self.looks)) {
                        self.flash(Flash::Using(who, camera), 3000);
                    }
                }
                let st = &mut self.st;
                st.in_use = v;
                self.dirty |= topic::PRIVACY;
            }
            Msg::Notes(e) => self.notes(e),
            Msg::Tray(e) => self.tray(e),
            Msg::Desks(d) => {
                if d != self.desks {
                    self.desks = d;
                    self.windows();
                    self.mission_windows();
                    self.mission_desks();
                }
            }
            Msg::Windows(wins::Change::List) => self.after(Tick::Windows, 40),
            Msg::Windows(wins::Change::Moved) => self.after(Tick::Look, 60),
            Msg::Windows(wins::Change::Dialog(h)) => {
                if st.cfg.general.pickers && !self.run.trial {
                    crate::files::instead(h);
                }
            }
            Msg::Aim(a) => self.aim_at(a),
            Msg::Sign(s) => self.sign(s),
            Msg::Windows(wins::Change::Taskbar) => {
                if !self.run.trial {
                    taskbar::cover();
                    self.after(Tick::Cover, 300);
                }
            }
            Msg::Stats(s, top) => {
                st.cpu.push_back(s.cpu);
                st.traffic.push_back((s.down as f32, s.up as f32));
                while st.cpu.len() > 60 {
                    st.cpu.pop_front();
                }
                while st.traffic.len() > 60 {
                    st.traffic.pop_front();
                }
                let disks = std::mem::take(&mut st.stats.disks);
                st.stats = s;
                if st.stats.disks.is_empty() {
                    st.stats.disks = disks;
                }
                if let Some(t) = top {
                    st.top = t;
                }
                self.dirty |= topic::STATS;
            }
            Msg::Programs(v) => self.activity_came(v),
            Msg::Ended(name, why) => {
                if let Some(w) = why {
                    self.say(w, &name);
                }
                self.after(Tick::Stats, 100);
            }
            Msg::Copied(c) => self.copied(c),
            Msg::Snapped(Some(c)) => self.snapped(c),
            Msg::Snapped(None) => self.say(tr("The picture could not be saved"), ""),
            Msg::Read(t) => self.read_out(t),
            Msg::Dragged => self.drag_on(),
            Msg::Taken(yes) => self.taken(yes),
            Msg::Icon(k, p) => {
                // Whatever is still in use will be asked for again.
                if st.icons.borrow().len() > 500 {
                    st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
                }
                st.icons.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                // Pictures come in swarms; one repaint does for all that come at about the same time.
                self.after(Tick::Icons, 24);
            }
            Msg::Apps(v) => {
                st.apps = v;
                self.mend_pins();
                self.windows();
                self.dirty |= topic::APPS | topic::SEARCH;
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&format!("{}: {name}", tr("That did not work")), &e),
            Msg::Uninstalled(id, name, Ok(())) => {
                let start = st.cfg.bar.start_pins.clone().filter(|v| v.contains(&id));
                let bar = Some(st.pins().to_vec()).filter(|v| v.contains(&id));
                if start.is_some() || bar.is_some() {
                    let without = |v: Vec<String>| v.into_iter().filter(|p| *p != id).collect::<Vec<_>>();
                    let (start, bar) = (start.map(without), bar.map(without));
                    self.set(|c| {
                        c.bar.start_pins = start.or(c.bar.start_pins.take());
                        c.bar.pins = bar.or(c.bar.pins.take());
                    });
                }
                self.apps_at = None;
                self.refresh_apps();
                // Its shortcut may go a moment later, so Start has another look when it opens.
                self.apps_at = None;
                self.say(&tr("{} is uninstalled").replace("{}", &name), "");
            }
            Msg::Pins(v) => {
                st.taskbar_pins = v.iter().map(|p| p.0.clone()).collect();
                // Files stands first until someone arranges the pins, as Finder does.
                if crate::install::has_files() && !st.taskbar_pins.iter().any(|p| p == crate::files::ID) {
                    st.taskbar_pins.insert(0, crate::files::ID.into());
                }
                st.shortcuts = v;
                self.mend_pins();
                self.windows();
            }
            Msg::Name(exe, name) => {
                st.names.insert(exe, name);
                self.dirty |= topic::APPS | topic::STATS;
            }
            Msg::Beat => {}
            Msg::Background(v) => {
                if st.background != v {
                    st.background = v;
                    self.dirty |= topic::APPS;
                }
            }
            Msg::ShelfMoved(dir) => {
                if !self.moved.contains(&dir) {
                    self.moved.push(dir);
                }
                self.after(Tick::Shelves, 350);
            }
            Msg::Shelf(dir, v) => self.shelved(dir, v),
            Msg::Camera(c) => {
                // Too late: it goes off again by itself.
                if self.looks {
                    self.st.mirror = match c {
                        Ok(c) => Mirror::On(Rc::new(c)),
                        Err(os::camera::Why::Denied) => Mirror::Denied,
                        Err(_) => Mirror::None,
                    };
                    self.dirty |= topic::VIEW;
                }
            }
            Msg::LoadsMoved => self.after(Tick::Loads, 250),
            Msg::Loads(v) => self.loads(v),
            Msg::Bin(full) => {
                if std::mem::replace(&mut st.bin_full, full) != full {
                    self.dirty |= topic::APPS;
                }
            }
            Msg::System(s, ok) => {
                if st.sys != *s {
                    st.sys = *s;
                    self.dirty |= topic::VIEW;
                }
                if !ok {
                    self.say(tr("Windows did not take that"), "");
                }
            }
            Msg::Part(p) => {
                match p {
                    Some(p) => st.parts.push(p),
                    None => st.weighing = false,
                }
                self.dirty |= topic::VIEW;
            }
            Msg::Recent(v) => {
                st.recent = v;
                self.dirty |= topic::SEARCH;
            }
            Msg::Files(q, v) => {
                if st.draft(Field::Search).trim() == q {
                    st.results.retain(|h| !matches!(h.icon, IconRef::File(_)));
                    st.results.extend(v.iter().map(crate::search::file_hit));
                    crate::search::sort(&mut st.results);
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::Weather(w) => match w {
                Some(w) => {
                    st.weather = Some(w);
                    self.dirty |= topic::WEATHER;
                    self.glance();
                }
                // Perhaps there is no network yet.
                None => self.later(Tick::Weather, 60_000),
            },
            Msg::Towns(v) => {
                st.towns = v;
                self.dirty |= topic::VIEW;
            }
            Msg::Events(v) => {
                st.events = v;
                self.dirty |= topic::AGENDA;
                self.glance();
            }
            Msg::Github(v) => {
                st.github = v;
                self.dirty |= topic::GITHUB;
            }
            Msg::Limits(accounts, found) => {
                if st.accounts != accounts || st.found != found {
                    (st.accounts, st.found) = (accounts, found);
                    self.dirty |= topic::LIMITS;
                }
                self.limits();
            }
            Msg::Release(a) => self.newest(a),
            Msg::Fetched(v) => {
                if st.update.busy() {
                    st.update.stage = Stage::Fetching(v);
                    self.dirty |= topic::UPDATE;
                }
            }
            Msg::Updated(Ok(())) => {
                st.update.stage = Stage::Ready;
                self.dirty |= topic::UPDATE;
                self.keep_timer();
                self.quit();
            }
            Msg::Updated(Err(e)) => {
                if self.panel() != Some(&What::Update) {
                    self.say(tr("That did not work"), &e);
                }
                self.st.update.stage = Stage::Failed(e);
                self.dirty |= topic::UPDATE;
            }
            Msg::Agents(now) => {
                if now != st.agents {
                    self.agents(now);
                }
            }
            Msg::Wallpaper(small, accent, blurred) => {
                st.wallpaper = Some(Bitmap::new(small.w, small.h, small.bgra));
                self.walls = blurred.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
                let accent = accent.unwrap_or(rancor_core::color::rgb(0x7aa2f7));
                let glass = !self.walls.is_empty();
                if accent != st.accent || glass {
                    st.accent = accent;
                    self.look();
                    self.restyle();
                }
                self.dirty |= topic::WALL;
                if self.st.cfg.lock.picture {
                    self.sign_in();
                }
            }
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                self.dirty |= topic::WALL;
            }
            Msg::ChosenFilm(path) => self.set(move |c| c.desktop.live = path),
            Msg::ChosenIcon(id, path) => self.set(move |c| {
                c.bar.icons.insert(id.clone(), path.clone());
            }),
            Msg::Picked(p) => self.picked(p),
        }
    }

    // The desktop around.

    /// Everything about how it looks: language, colours, motion.
    pub fn look(&mut self) {
        let (cfg, sys) = (&self.st.cfg, self.st.look);
        rancor_core::i18n::set_polish(match cfg.general.language {
            Lang::Auto => sys.polish,
            Lang::En => false,
            Lang::Pl => true,
        });
        let dark = match cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => sys.dark,
        };
        // During the first run there is another picture behind everything.
        let found = if self.intro.is_some() { intro::EMBER } else { self.st.accent };
        let accent = Color::parse(&cfg.look.accent).unwrap_or(found);
        self.motion = Motion {
            style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: !sys.animations,
        };
        self.st.glass = cfg.look.glass.settled(self.modest || self.st.battery.is_some_and(|b| b.saver));
        self.st.pal = Palette::new(dark, accent, cfg.look.tint);
        self.frames();
    }
    /// What is around the windows of other programs.
    fn frames(&self) {
        if self.run.trial {
            return;
        }
        let (t, pal) = (&self.st.cfg.tiles, &self.st.pal);
        frames::wear(frames::Look {
            active: t.border.then(|| pal.accent.bits()),
            corners: match t.corners {
                Corners::Auto => frames::Corners::Default,
                Corners::Round => frames::Corners::Round,
                Corners::Small => frames::Corners::Small,
                Corners::Square => frames::Corners::Square,
            },
            title: t.titles.then_some(if pal.dark { (0x1e1e20, 0xf5f5f7) } else { (0xf2f2f4, 0x1d1d1f) }),
        });
    }
    /// Without transparency in Windows there is nothing to blur.
    fn solid(&self) -> bool {
        !self.st.look.transparency || self.st.glass == Glass::Solid
    }
    pub fn restyle(&mut self) {
        let solid = self.solid();
        for s in &mut self.screens {
            let world = self.intro.as_ref().filter(|i| i.on.id == s.m.id).and_then(|i| i.wall.as_ref());
            let wall = world.or_else(|| self.walls.get(&s.m.id)).filter(|_| self.st.glass == Glass::Wallpaper);
            let _ = s.restyle(&self.st, self.motion, solid, wall);
        }
        self.dirty = topic::ALL;
    }
    pub fn wallpaper(&self) {
        let v = if self.st.glass == Glass::Wallpaper { self.screens.iter().map(|s| (s.m.id, s.m.x, s.m.y, s.m.w, s.m.h)).collect() } else { vec![] };
        let main = self.screens.first().map_or((0, 0), |s| (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2));
        jobs::wallpaper(&self.link, main, v);
    }

    fn monitors(&self) -> Vec<util::Monitor> {
        let all = util::monitors();
        match self.run.screens {
            0 if self.st.cfg.bar.all_screens => all,
            0 => all.into_iter().take(1).collect(),
            bits => all.into_iter().enumerate().filter(|(n, _)| bits >> n & 1 == 1).map(|m| m.1).collect(),
        }
    }
    fn build(&mut self) -> Result<()> {
        self.modest = rancor_platform::system::modest();
        self.look();
        let mut left: Vec<(util::Monitor, Ground)> = self.screens.drain(..).map(|s| (s.m.clone(), s.vacate())).collect();
        let (mut wrong, again) = (None, !left.is_empty());
        for m in self.monitors() {
            let seat = left.iter().position(|(of, _)| *of == m).map(|i| left.swap_remove(i).1);
            match Overlay::new(&self.gfx, &self.st, &m, seat) {
                Ok(o) => self.screens.push(o),
                Err(e) => {
                    wrong = Some(e);
                    break;
                }
            }
        }
        left.into_iter().for_each(|(_, s)| s.give_up());
        if let Some(e) = wrong {
            return Err(e);
        }
        for s in &self.screens {
            crate::drop::accept(s.input);
        }
        self.st.monitor = self.screens.first().map_or(0, |s| s.m.id);
        self.sharpen();
        self.restyle();
        if again {
            // Every maximised window moves for that, and nobody gets a word in meanwhile. What has changed is to be seen first.
            self.after(Tick::Reserve, 450);
        } else {
            self.reserve();
        }
        Ok(())
    }
    /// Pictures of apps as large as they get, and no larger.
    fn sharpen(&mut self) {
        let px = if self.screens.iter().any(|s| s.scale > 1.55) { 96 } else { 64 };
        // As large as they get under the pointer.
        let most = self.screens.iter().map(|s| s.scale).fold(1.0, f32::max) * self.st.cfg.bar.size * if self.st.cfg.bar.magnify { self.st.cfg.bar.growth } else { 1.0 };
        let tile = ((most / 16.0).ceil() as i32 * 16).clamp(64, 224);
        if crate::icons::SIZE.swap(px, Relaxed) != px || crate::icons::TILE_SIZE.swap(tile, Relaxed) != tile {
            self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
        }
    }
    /// Screens came, went or changed size.
    fn rebuild(&mut self) {
        let same = {
            let now = self.monitors();
            now.len() == self.screens.len() && now.iter().zip(&self.screens).all(|(a, b)| *a == b.m)
        };
        if same {
            if self.gfx.recover() {
                self.restyle();
            }
            return;
        }
        let open = self.panel().cloned().filter(|w| matches!(w, What::Settings(_) | What::Welcome(_)));
        self.start_over();
        let _ = self.to.light.send(power::Cmd::Refresh);
        // Whoever has just changed the screen has to see the question about it.
        if let Some(w) = open.or(self.st.testing.is_some().then_some(What::Settings(Page::Display))) {
            self.open(w, None, None);
        }
    }
    pub fn start_over(&mut self) {
        (self.shown, self.hover, self.pointer, self.focus) = (Shown::default(), None, None, None);
        self.grab = crate::input::Grab::None;
        let lost = self.gfx.recover();
        // Choosing another style during the first run is no reason to end it.
        let screens = self.monitors();
        self.intro.take_if(|i| lost || !screens.contains(&i.on));
        if self.build().is_ok() {
            if self.failed >= GIVE_BACK {
                self.take_over();
            }
            self.failed = 0;
        } else {
            self.after(Tick::Display, 2000);
            self.failed += 1;
            if self.failed == GIVE_BACK && !self.run.trial {
                // Nothing to show, so nobody should have to do without the real one.
                keys::stop();
                tray::stop();
                taskbar::restore();
            }
        }
        self.wallpaper();
        self.look_around();
    }

    /// Hide the taskbar, take the keys: whatever the settings say.
    pub fn take_over(&mut self) {
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        keys::WIN.store(on && g.win_key, Relaxed);
        keys::ALT_TAB.store(on && g.alt_tab, Relaxed);
        keys::OVERVIEW.store(on && g.overview, Relaxed);
        keys::SHOTS.store(on && g.shots, Relaxed);
        keys::PRINT.store(on && g.shots && rancor_platform::system::snips_on_print(), Relaxed);
        keys::VOLUME.store(on && g.media_keys, Relaxed);
        keys::ACTIVITY.store(on && g.activity_key, Relaxed);
        let t = &self.st.cfg.tiles;
        keys::TILES.store(on && t.keys, Relaxed);
        if on && !self.game && t.lights {
            lights::start();
        } else {
            lights::stop();
        }
        let i = &self.st.cfg.input;
        keys::EMOJI.store(on && i.emoji, Relaxed);
        keys::MAC.store(on && i.mac_keys, Relaxed);
        keys::set_shorts(if on { i.shorts.clone() } else { vec![] });
        let i = i.clone();
        if on && !self.game && i.gestures {
            pad::start(self.link.post(Msg::Sign));
        } else {
            pad::stop();
        }
        if on && !self.game && i.smooth {
            wheel::start();
        } else {
            wheel::stop();
        }
        arrange::GAP.store(t.gap as u32, Relaxed);
        if on && !self.game && t.edges {
            arrange::start(self.link.post(Msg::Aim));
        } else {
            arrange::stop();
        }
        let g = &self.st.cfg.general;
        let t = &self.st.cfg.tiles;
        // The list of Windows does the job when ours has nothing to show.
        let clips = g.clips_key && self.st.cfg.feeds.clipboard;
        keys::CLIPS.store(on && clips, Relaxed);
        if on && !self.game && (g.win_key || g.alt_tab || g.overview || g.media_keys || g.shots || g.activity_key || clips || t.keys || i.emoji || i.mac_keys || !i.shorts.is_empty()) {
            keys::start(self.link.post(Msg::Key));
        } else {
            keys::stop();
        }
        if on && !self.run.hands_off {
            match std::env::current_exe() {
                Ok(e) if g.folders => {
                    let _ = rancor_platform::defaults::folders(&e, tr("Open in Files"));
                }
                _ => rancor_platform::defaults::folders_back(),
            }
            let l = &self.st.cfg.lock;
            match std::env::current_exe() {
                Ok(e) if l.on => _ = rancor_platform::saver::start(&e, l.after as u32),
                _ => rancor_platform::saver::restore(),
            }
        }
        if on && g.replace_taskbar {
            if taskbar::hide().is_ok() {
                self.after(Tick::Cover, 500);
            }
            tray::start(self.link.post(Msg::Tray));
        } else if on {
            tray::stop();
            taskbar::restore();
            self.st.tray.clear();
        }
        self.reserve();
    }
    /// Keep maximised windows off the bar, or keep an eye on whether they reach it.
    fn reserve(&mut self) {
        let c = &self.st.cfg;
        wins::FOLLOW.store(c.bar.hide == Hide::Covered, Relaxed);
        let on = c.bar.reserve_space && c.general.replace_taskbar && !self.run.trial;
        for s in &mut self.screens {
            s.reserve(&self.st, on);
        }
    }

    pub fn refresh_apps(&mut self) {
        if self.apps_at.is_none_or(|t| t.elapsed().as_secs() > 600) {
            self.apps_at = Some(Instant::now());
            jobs::apps(&self.link);
        }
    }

    /// Exchange pins that cannot be started for the apps they stand for.
    fn mend_pins(&mut self) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mend = |v: &[String]| rancor_core::tasks::mend(v, &st.shortcuts, &apps);
        let (bar, start) = (st.cfg.bar.pins.as_deref().map(mend), st.cfg.bar.start_pins.as_deref().map(mend));
        st.taskbar_pins = mend(&st.taskbar_pins);
        self.set(|c| (c.bar.pins, c.bar.start_pins) = (bar, start));
    }

    /// Read the list of windows and match them with apps.
    pub fn windows(&mut self) {
        let list = self.lister.list();
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mut owner = HashMap::new();
        for w in &list {
            let id = rancor_core::tasks::match_app(&w.aumid, &w.exe, &apps).map(|i| st.apps[i].id.clone()).unwrap_or_else(|| {
                // A pinned program that is not in the app list goes by its path.
                if !w.exe.is_empty() {
                    w.exe.clone()
                } else {
                    w.aumid.clone()
                }
            });
            owner.insert(w.hwnd, id);
        }
        let pairs: Vec<(isize, String)> = list.iter().map(|w| (w.hwnd, owner[&w.hwnd].clone())).collect();
        let pins = st.pins().to_vec();
        let mut tasks = rancor_core::tasks::arrange(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps);
        if st.mac() {
            // What is only open for now stands behind a line of its own.
            tasks.sort_by_key(|t| !t.pinned);
            if st.cfg.bar.recents {
                let there = |id: &str| tasks.iter().any(|t| t.id == id) || st.cfg.bar.hidden_apps.iter().any(|h| h == id) || !st.apps.iter().any(|a| a.id == id);
                let more = rancor_core::dock::lately(&st.lately, tasks.iter().filter(|t| !t.pinned).count(), there);
                let more: Vec<_> = more.into_iter().map(|id| rancor_core::tasks::Task { id: id.into(), windows: vec![], pinned: false }).collect();
                tasks.extend(more);
            }
        }
        // Those that are away have a place of their own, in the order they left.
        let away: Vec<isize> = list.iter().filter(|w| w.minimized && st.mac() && !st.cfg.bar.minimise).map(|w| w.hwnd).collect();
        rancor_core::dock::put_away(&mut st.small, &away);
        for h in &st.small {
            st.shapes.entry(*h).or_insert_with(|| wins::shape(*h));
        }
        st.shapes.retain(|h, _| st.small.contains(h));
        for id in owner.values() {
            if id.contains(":\\") && !st.apps.iter().any(|a| a.id == *id) && !st.names.contains_key(id) {
                st.names.insert(id.clone(), util::file_stem(id));
                jobs::describe(&self.link, id.clone());
            }
        }
        if tasks != st.tasks || list != st.wins {
            self.dirty |= topic::APPS;
        }
        let count = |t: &[rancor_core::tasks::Task]| t.iter().map(|t| (t.id.clone(), t.windows.is_empty())).collect::<Vec<_>>();
        if count(&tasks) != count(&st.tasks) {
            // Programs take their time to end after the last window is gone.
            self.timers.retain(|t| t.0 != Tick::Background);
            self.timers.push((Tick::Background, Instant::now() + Duration::from_millis(2500)));
        }
        st.attention.retain(|h| owner.contains_key(h));
        (st.wins, st.owner, st.tasks) = (list, owner, tasks);
        self.activated();
        self.take_seats();
        if let Some(p) = &self.passing {
            if let Some(h) = self.st.wins.iter().find(|w| !w.minimized && !p.known.contains(&w.hwnd)).map(|w| w.hwnd) {
                self.pass_to(h);
            }
        }
    }

    /// Several fingers on the touchpad.
    fn sign(&mut self, s: Sign) {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        if self.game || self.run.hands_off {
            return;
        }
        match s {
            Sign::Up if !self.overview() => self.toggle_mission(None),
            Sign::Down if self.overview() => self.toggle_mission(None),
            Sign::Up => {}
            Sign::Down => {
                // All windows of the app in front.
                if let Some(id) = self.st.owner.get(&self.st.active).cloned() {
                    self.toggle_mission(Some(id));
                }
            }
            // The picture goes with the fingers.
            Sign::Left | Sign::Right if self.st.cfg.input.sides == Sides::Desktops => keys::send(&[VK_LWIN, VK_CONTROL], if s == Sign::Left { VK_RIGHT } else { VK_LEFT }),
            Sign::Left | Sign::Right => {
                // The one used before, and back.
                let front = self.st.owner.get(&self.st.active).cloned();
                let mut apps: Vec<(String, isize)> = vec![];
                for w in self.st.wins.iter().filter(|w| !w.minimized) {
                    if let Some(o) = self.st.owner.get(&w.hwnd).filter(|o| !apps.iter().any(|a| a.0 == **o)) {
                        apps.push((o.clone(), w.hwnd));
                    }
                }
                apps.retain(|a| Some(&a.0) != front.as_ref());
                if let Some(a) = if s == Sign::Left { apps.first() } else { apps.last() } {
                    wins::activate(a.1);
                }
            }
            Sign::Pinch => self.open(What::Start, Some(self.here()), None),
            Sign::Spread => keys::send(&[VK_LWIN], VK_D),
        }
    }
    /// A window is on the pointer, and this is where it would go.
    fn aim_at(&mut self, a: Option<arrange::Aim>) {
        self.shown.aim = a;
        self.aside();
        for s in &mut self.screens {
            if s.haul(&self.st, self.motion, None, a.as_ref(), 0).is_err() {
                self.dirty |= topic::VIEW;
            }
        }
    }

    /// Keep where the windows are now, under a name.
    pub fn keep_layout(&mut self, name: String) {
        let st = &mut self.st;
        let seats: Vec<_> = st.wins.iter().filter(|w| !w.minimized).filter_map(|w| arrange::seat(w.hwnd, st.owner.get(&w.hwnd)?)).collect();
        if seats.is_empty() {
            return self.say(tr("There is no window to remember"), "");
        }
        let new = Arrangement { name, seats };
        match st.layouts.iter_mut().find(|l| l.name == new.name) {
            Some(l) => *l = new,
            None => st.layouts.push(new),
        }
        self.unsaved.layouts = true;
        self.later(Tick::Save, 500);
        self.dirty |= topic::VIEW;
    }
    /// Everything of an arrangement to its place. What is not open is started, and gets its place when it comes.
    pub fn lay_out(&mut self, n: usize) {
        let Some(l) = self.st.layouts.get(n).cloned() else { return };
        self.close(false);
        if self.run.hands_off {
            return;
        }
        // The one in front of an app goes first.
        let open = self.st.wins.iter().filter_map(|w| Some((w.hwnd, self.st.owner.get(&w.hwnd)?.as_str())));
        let found = tiling::seat(&l.seats, open);
        self.seats.clear();
        let mut there = vec![];
        let mut start: Vec<String> = vec![];
        for (s, h) in l.seats.into_iter().zip(found) {
            match h {
                Some(h) => there.push((h, s)),
                None => {
                    // Several windows of one app: most open only one, the others come if they come.
                    if !start.contains(&s.app) {
                        start.push(s.app.clone());
                    }
                    self.seats.push((s, Instant::now() + Duration::from_secs(25)));
                }
            }
        }
        self.seated = self.st.wins.iter().map(|w| w.hwnd).collect();
        util::thread("arrange", move || {
            // The first of them ends up in front.
            there.iter().rev().for_each(|(h, s)| arrange::sit(*h, s));
            if let Some((h, _)) = there.first() {
                wins::front(*h);
            }
            for id in start {
                rancor_platform::apps::launch(&id, false);
            }
        });
    }
    /// New windows of apps that were started for an arrangement.
    fn take_seats(&mut self) {
        self.seats.retain(|s| s.1 > Instant::now());
        if self.seats.is_empty() {
            return;
        }
        for w in self.st.wins.iter().filter(|w| !w.minimized && !self.seated.contains(&w.hwnd)) {
            let Some(i) = self.st.owner.get(&w.hwnd).and_then(|o| self.seats.iter().position(|s| s.0.app == *o)) else { continue };
            let (s, h) = (self.seats.remove(i).0, w.hwnd);
            util::thread("arrange", move || {
                // Many put themselves somewhere first.
                std::thread::sleep(Duration::from_millis(350));
                arrange::sit(h, &s);
            });
        }
        self.seated = self.st.wins.iter().map(|w| w.hwnd).collect();
    }

    /// Find out which apps of the dock go on without a window.
    fn background(&mut self) {
        let st = &mut self.st;
        if !st.mac() || !st.cfg.bar.dots {
            st.background.clear();
            return;
        }
        let ours = |id: &str| id == crate::files::ID || id.starts_with("steam:") || id.eq_ignore_ascii_case(rancor_core::tasks::EXPLORER);
        let of = |t: &rancor_core::tasks::Task| (t.id.clone(), st.app(&t.id).map(|a| a.target.clone()).filter(|t| !t.is_empty()).unwrap_or(t.id.clone()));
        let v: Vec<_> = st.tasks.iter().filter(|t| t.windows.is_empty() && !ours(&t.id)).map(of).collect();
        if v.is_empty() {
            st.background.clear();
        } else {
            jobs::background(&self.link, v);
        }
    }
    /// Look into the folders of the dock and keep an eye on them.
    fn shelve(&mut self) {
        let on = self.st.mac() && self.st.cfg.bar.places;
        let dirs: Vec<String> = self.st.cfg.bar.stacks.iter().filter(|_| on).map(|s| self.st.folder(&s.path)).collect();
        self.watches.retain(|d, _| dirs.contains(d));
        self.st.shelves.retain(|d, _| dirs.contains(d));
        for d in dirs {
            if !self.watches.contains_key(&d) {
                let (link, dir) = (self.link.clone(), d.clone());
                if let Some(w) = os::folder::watch(&d, move || link.send(Msg::ShelfMoved(dir.clone()))) {
                    self.watches.insert(d.clone(), w);
                }
            }
            self.shelf(&d);
        }
    }
    pub fn shelf(&self, dir: &str) {
        // What is below a folder is sorted the way the folder is.
        let of = |s: &&rancor_core::config::Stack| dir.to_lowercase().starts_with(&self.st.folder(&s.path).to_lowercase());
        let by = self.st.cfg.bar.stacks.iter().filter(of).max_by_key(|s| s.path.len()).map_or(Default::default(), |s| s.sort);
        jobs::shelf(&self.link, dir.into(), by);
    }
    fn shelved(&mut self, dir: String, v: Option<Vec<rancor_core::listing::Item>>) {
        let was = self.st.shelves.insert(dir.clone(), v.clone());
        if was.as_ref() == Some(&v) {
            return;
        }
        self.dirty |= topic::SHELVES;
        // A download has arrived: its folder hops once, as in macOS.
        let part = |n: &str| ["crdownload", "part", "tmp", "partial", "download"].contains(&rancor_core::listing::extension(n).as_str());
        if let (Some(Some(was)), Some(now), true) = (was, &v, self.st.cfg.bar.hops) {
            let key = self.st.cfg.bar.stacks.iter().find(|s| s.path == rancor_core::config::DOWNLOADS && self.st.folder(&s.path) == dir).map(|s| format!("stack:{}", s.path));
            let new = now.iter().take(3).any(|i| !part(&i.name) && !was.iter().any(|w| w.name == i.name)) && now.len() >= was.len();
            if let Some(k) = key.filter(|_| new) {
                self.poke(&k, Poke::Hop(LEAP));
            }
        }
    }
    /// Where windows fly to when they are minimised.
    fn landings(&self) {
        let one = |w: &wins::Win| {
            let s = self.screen(w.monitor).or(self.screens.first())?;
            let r = s.landing(&self.st, w.hwnd)?;
            Some((w.hwnd, [r.x, r.y, r.right(), r.bottom()].map(|v| v.round() as i16)))
        };
        win::landings(self.st.wins.iter().filter_map(one).collect());
    }

    /// Step aside on screens where something covers everything; let go of the keys during games.
    pub fn look_around(&mut self) {
        let front = wins::foreground();
        let mut covered: Vec<isize> = vec![];
        self.reached.clear();
        for s in &self.screens {
            let reaches = |w: &wins::Win| !w.minimized && wins::reaches(w.hwnd, s.m.id, s.area(&self.st));
            if self.st.cfg.bar.hide == Hide::Covered && self.st.wins.iter().any(reaches) {
                self.reached.push(s.m.id);
            }
            // What is in front on that screen decides, not only what has the keyboard.
            let top = self.st.wins.iter().find(|w| w.monitor == s.m.id && !w.minimized).map(|w| w.hwnd);
            if [Some(front), top].into_iter().flatten().any(|h| wins::fullscreen(h) == Some(s.m.id)) {
                covered.push(s.m.id);
            }
        }
        let game = self.st.cfg.games.step_aside && !covered.is_empty() && {
            let exe = self.st.wins.iter().find(|w| w.hwnd == front).map(|w| w.exe.to_lowercase()).unwrap_or_default();
            let known = exe.contains("\\steamapps\\common\\") || self.st.cfg.games.exes.iter().any(|e| exe.ends_with(&e.to_lowercase()));
            wins::fullscreen(front).is_some() && known || wins::game_running()
        };
        if game != self.game {
            self.game = game;
            if game {
                self.close(false);
                keys::stop();
            } else {
                self.take_over();
            }
            for s in &self.screens {
                s.vanish(game);
            }
            self.dirty |= topic::CLOCK;
        }
        self.covered = covered;
        self.stray();
        self.aside();
    }
    /// The bar came out for the pointer. It goes away again soon after the pointer has left it.
    fn stray(&mut self) {
        let Some(m) = self.revealed else {
            self.strayed = None;
            return;
        };
        let full = self.covered.contains(&m);
        let near = self.screens.iter().any(|s| s.m.id == m && self.near(s));
        let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || self.focus.is_some() || !matches!(self.grab, crate::input::Grab::None);
        if !full && (near || busy) {
            self.strayed = None;
        } else if full || self.strayed.get_or_insert_with(Instant::now).elapsed() >= GRACE {
            (self.revealed, self.strayed) = (None, None);
            return self.aside();
        }
        self.after(Tick::Near, 80);
    }
    /// Show as much of the bar on each screen as is wanted there.
    pub fn aside(&mut self) {
        let open = if let Some(What::Stack(key, _)) = self.panel() { Some(key.clone()) } else { None };
        if open != self.st.unfolded {
            self.st.unfolded = open;
            self.dirty |= topic::APPS;
        }
        for n in 0..self.screens.len() {
            let id = self.screens[n].m.id;
            let full = self.covered.contains(&id);
            self.screens[n].keep_off(&self.st, full);
            let s = &self.screens[n];
            let away = full || self.st.cfg.bar.hide == Hide::Always || self.reached.contains(&id);
            // It does not leave from under the pointer, except for something that is full screen.
            if away && !full && s.side == Side::Here && self.revealed.is_none() && self.near(s) {
                self.revealed = Some(id);
                self.after(Tick::Near, 80);
            }
            let s = &self.screens[n];
            let panel = self.shown.panel.as_ref().filter(|p| p.monitor == id).map(|p| in_the_middle(&p.what));
            let cargo = self.shown.cargo.as_ref().is_some_and(|c| s.concerns(c)) || self.shown.aim.is_some_and(|a| a.monitor == id) || self.taking.as_ref().is_some_and(|t| s.touches(t.size, t.at));
            let menu = self.shown.menu.as_ref().is_some_and(|p| p.monitor == id);
            // The card of a screenshot is the pill still, and the rest of the bar stays away.
            let shot = panel.is_some() && self.panel() == Some(&What::Shot);
            // Nor does the pill, while it is pointed at.
            let pointed = s.side == Side::Pill && matches!(self.hover, Some((w, Slot::Bar(Island::Pill), _)) if w == s.input);
            let side = Side::of(Scene {
                away,
                revealed: self.revealed == Some(id),
                used: panel == Some(false) && !shot || panel.is_none() && menu,
                middle: panel == Some(true) || cargo,
                news: pointed || shot || self.news(full),
            });
            // The menu bar never leaves for a window, only for something that is full screen.
            let side = match side {
                _ if !self.st.mac() || full => side,
                _ if away && self.revealed != Some(id) => Side::Menu,
                _ => Side::Here,
            };
            if s.side != side {
                let from = self.along(&self.screens[n]);
                self.screens[n].step_aside(&self.st, self.motion, side, from);
                self.dirty |= topic::CLOCK;
            }
            if pointed {
                self.after(Tick::Look, 400);
            }
        }
    }
    /// Has the pill something to say that is worth coming out for? Over a video only the volume is.
    fn news(&self, full: bool) -> bool {
        let (st, now) = (&self.st, Instant::now());
        let secs = Duration::from_secs(st.cfg.alerts.seconds as u64);
        // A code is offered for longer than anyone wants the pill in the way.
        let code = st.code.as_ref().is_some_and(|c| c.until > now && (c.copied || c.until - now + secs > CODE));
        let shot = st.shot.is_some_and(|s| s.until > now);
        st.volume_until.is_some_and(|t| t > now)
            || !full && (shot || st.flash.as_ref().is_some_and(|f| f.1 > now) || st.phones.as_ref().is_some_and(|p| p.2 > now) || st.toast.as_ref().is_some_and(|t| t.until > now) || code)
    }
    /// Where the pointer is on the desktop. Automatic checks only pretend to have one.
    pub fn pointer(&self) -> (i32, i32) {
        if self.run.hands_off {
            self.last
        } else {
            util::cursor()
        }
    }
    /// How far the pointer is from the edge the bar is at, if it is on that screen.
    pub fn depth(&self, s: &Overlay) -> Option<i32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then_some(match self.st.edge(Island::Apps) {
            Edge::Bottom => s.m.y + s.m.h - y,
            Edge::Top => y - s.m.y,
            Edge::Left => x - s.m.x,
            Edge::Right => s.m.x + s.m.w - x,
        })
    }
    /// Where along the bar the pointer is, if it is on that screen.
    fn along(&self, s: &Overlay) -> Option<f32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then(|| s.point(x - s.m.x, 0).0)
    }
    fn near(&self, s: &Overlay) -> bool {
        let at = self.pointer();
        // Along the edge it is on its way there.
        self.depth(s).is_some_and(|d| d <= AT_EDGE) || s.over(&self.st, at)
    }

    fn power(&mut self) {
        let b = power::battery();
        if let (Some(was), Some(now)) = (&self.st.battery, &b) {
            let low = |b: &power::Battery| !b.plugged && b.percent <= 20;
            let empty = |b: &power::Battery| !b.plugged && b.percent <= 10;
            let news = was.plugged != now.plugged || low(now) && !low(was) || empty(now) && !empty(was);
            if news && !self.st.cfg.island.off.contains(&Live::Power) {
                self.st.battery = b;
                self.dirty |= topic::POWER;
                self.flash(Flash::Power, 3200);
            }
        }
        if b != self.st.battery {
            self.st.battery = b;
            self.dirty |= topic::POWER;
            let was = self.st.glass;
            self.look();
            if was != self.st.glass {
                self.wallpaper();
                self.after(Tick::Restyle, 25);
            }
        }
    }
    /// Say it in the pill for a moment.
    pub fn flash(&mut self, f: Flash, ms: u64) {
        self.st.flash = Some((f, Instant::now() + Duration::from_millis(ms)));
        self.dirty |= topic::PILL;
    }
    /// Keep an eye on the folder for downloads, if anybody wants to know.
    pub fn watch_loads(&mut self) {
        let on = self.st.island() && !self.st.cfg.island.off.contains(&Live::Downloads);
        if on == self.incoming.is_some() {
            return;
        }
        let link = self.link.clone();
        let dir = self.st.folder(rancor_core::config::DOWNLOADS);
        self.incoming = if on && !dir.is_empty() { os::folder::watch(&dir, move || link.send(Msg::LoadsMoved)) } else { None };
        if on {
            self.after(Tick::Loads, 500);
        } else {
            self.st.loads.clear();
        }
    }
    /// What is on its way, just now. While there is something, look again.
    fn loads(&mut self, v: Vec<(String, String, u64)>) {
        let now = Instant::now();
        let old = std::mem::take(&mut self.st.loads);
        for (part, path, size) in v {
            // One that was left lying there a long time ago does not count until it grows.
            let was = self.seen.insert(part.clone(), size);
            let before = old.iter().find(|l| l.part == part);
            let grew = was.is_some_and(|w| w != size) || was.is_none() && self.incoming_ready;
            let since = before.map(|b| b.grew);
            match (grew, since) {
                (false, None) => {}
                (false, Some(t)) if t.elapsed() > Duration::from_secs(20) => {}
                (true, _) => {
                    let speed = before.filter(|b| size > b.size).map_or(0.0, |b| (size - b.size) as f64 / b.grew.elapsed().as_secs_f64().max(0.2));
                    let speed = before.filter(|b| b.speed > 0.0).map_or(speed, |b| b.speed * 0.6 + speed * 0.4);
                    self.st.loads.push(Load { part, path, size, speed, grew: now });
                }
                (false, Some(t)) => self.st.loads.push(Load { part, path, size, speed: if t.elapsed() > Duration::from_secs(4) { 0.0 } else { before.map_or(0.0, |b| b.speed) }, grew: t }),
            }
        }
        self.incoming_ready = true;
        // Which of them are complete?
        let done = old.iter().find(|o| !self.st.loads.iter().any(|l| l.part == o.part) && !std::path::Path::new(&o.part).exists() && std::path::Path::new(&o.path).is_file());
        if let Some(d) = done.map(|d| d.path.clone()) {
            self.flash(Flash::Loaded(d), 4500);
        }
        self.seen.retain(|p, _| std::path::Path::new(p).exists());
        if self.st.loads != old {
            self.dirty |= topic::PILL;
        }
        if !self.st.loads.is_empty() {
            self.later(Tick::Loads, 1000);
        }
    }
    /// Give the time since the last look to the app that was in front, unless nobody was there.
    fn screen_time(&mut self) {
        let now = util::now();
        let secs = now - self.used.1;
        self.used.1 = now;
        if self.visible && (1..=300).contains(&secs) && util::idle_seconds() < 180 && !self.used.0.is_empty() {
            let id = self.used.0.clone();
            self.st.screen.add(self.st.today(), &id, secs);
            self.unsaved.screen = true;
            self.after(Tick::Save, 60_000);
            self.dirty |= topic::SCREEN;
        }
    }

    // Panels.

    pub fn panel(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// The screen to open something on when nobody said which.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let m = util::monitor_at(x, y);
        if self.screens.iter().any(|s| s.m.id == m) {
            m
        } else {
            self.st.monitor
        }
    }
    pub fn screen(&self, id: isize) -> Option<&Overlay> {
        self.screens.iter().find(|s| s.m.id == id)
    }

    /// Open a panel. `from`: what it belongs to; found out when not given.
    pub fn open(&mut self, what: What, monitor: Option<isize>, from: Option<Rect>) {
        self.end_mission(None);
        if !matches!(what, What::Welcome(_)) && matches!(self.panel(), Some(What::Welcome(_))) {
            self.set(|c| c.general.welcomed = true);
        }
        if what == What::Welcome(0) && !self.run.hands_off && self.intro.as_ref().is_none_or(|i| i.leaving) {
            // Somebody wants to see it again.
            self.close(false);
            self.curtain_up();
            if self.intro.is_some() {
                return self.later(Tick::Welcome, if self.motion.reduced { 300 } else { intro::NAMED.as_millis() as u64 });
            }
        }
        self.close_menu();
        self.cancel(Tick::Unhover);
        let stage = self.intro.as_ref().filter(|_| matches!(what, What::Welcome(_))).map(|i| i.on.id);
        let monitor = stage.or(monitor).unwrap_or_else(|| match &self.shown.panel {
            Some(p) => p.monitor,
            None => self.here(),
        });
        let island = match &what {
            What::Widget(i) => *i,
            What::Weather | What::Quick(_) => Island::Status,
            What::Windows(_) | What::Stack(..) => Island::Apps,
            What::Centre => Island::Status,
            What::Home if self.st.mac() => Island::Status,
            What::Live => Island::Pill,
            _ => Island::Pill,
        };
        let from = from.or_else(|| {
            let s = self.screen(monitor)?;
            s.island(island).or_else(|| s.island(Island::Pill)).or_else(|| s.island(Island::Status))
        });
        let fresh = self.panel() != Some(&what);
        if let What::Settings(p) = what {
            let (v, i) = &mut self.st.trail;
            if !matches!(self.shown.panel.as_ref().map(|p| &p.what), Some(What::Settings(_))) {
                (*v, *i) = (vec![p], 0);
            } else if v.get(*i) != Some(&p) {
                v.truncate(*i + 1);
                v.push(p);
                *i = v.len() - 1;
            }
        }
        let was = std::mem::take(&mut self.soft);
        self.shown.panel = Some(Panel { what: what.clone(), monitor, from: from.unwrap_or(rect(0.0, 0.0, 0.0, 0.0)) });
        self.passing = None;
        self.shown.tip = None;
        self.st.monitor = monitor;
        self.focus = None;
        self.set_field(None);
        if fresh || was {
            self.prepare(&what);
        }
        self.dirty |= topic::VIEW;
        if what != What::Switcher && !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                let front = wins::foreground();
                if front != h {
                    if !self.screens.iter().any(|s| s.input == front) {
                        self.before = front;
                    }
                    self.later(Tick::Keyboard, 1);
                }
            }
        }
    }
    /// Open by pointing: no keyboard, and it leaves with the pointer.
    pub fn open_soft(&mut self, what: What, monitor: isize, from: Rect) {
        self.shown.panel = Some(Panel { what, monitor, from });
        self.shown.tip = None;
        self.soft = true;
        self.dirty |= topic::VIEW;
    }
    /// Have ready what a panel is going to show.
    fn prepare(&mut self, w: &What) {
        let watch = matches!(w, What::Quick(Quick::Sound) | What::Settings(Page::Sound));
        let _ = self.to.audio.send(audio::Cmd::Watch(watch));
        if !matches!(w, What::Settings(Page::Storage)) {
            jobs::stop_weighing();
            self.st.weighing = false;
        }
        if !matches!(w, What::Settings(Page::Phone)) {
            self.stop_meeting();
        }
        match w {
            What::Start => {
                self.st.drafts.insert(Field::Search, TextBox::default());
                (self.st.results, self.st.selected) = (vec![], 0);
                self.set_field(Some(Field::Search));
                self.refresh_apps();
                if self.st.cfg.search.recent {
                    jobs::recent(&self.link);
                }
            }
            What::Clips => self.open_clips(),
            What::Emoji => self.open_emoji(),
            What::Activity => self.open_activity(),
            What::Messages => self.open_messages(),
            What::Centre => {
                self.st.day = self.st.today();
                self.st.now = util::local_now();
                self.st.arranging = false;
                self.st.spread.clear();
                self.screen_time();
                // How full the batteries of headphones are.
                let _ = self.to.net.send(net::Cmd::Refresh);
            }
            What::Home => {
                self.st.tab = Tab::All;
                self.st.day = self.st.today();
                self.st.now = util::local_now();
            }
            What::Quick(q) => {
                self.st.mode = power::mode();
                self.st.plans = power::plans();
                let _ = self.to.light.send(power::Cmd::Refresh);
                match q {
                    Quick::Wifi | Quick::Bluetooth => {
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Quick::Main => {
                        let _ = self.to.net.send(net::Cmd::Refresh);
                    }
                    _ => {}
                }
            }
            What::Stack(_, dir) => self.shelf(&dir.clone()),
            What::Update if self.st.update.release.is_none() => self.look_for_update(),
            What::Widget(Island::Wallpaper) => jobs::wallpapers(&self.link),
            What::Widget(Island::Ai) => self.after(Tick::Limits, 0),
            What::Widget(Island::ScreenTime) => {
                self.st.screen_day = 0;
                self.screen_time();
            }
            What::Widget(Island::Memory | Island::Cpu | Island::Disk | Island::Network) => {
                self.st.top.clear();
                self.later(Tick::Stats, 0);
            }
            What::Settings(p) => {
                match p {
                    Page::Wifi | Page::Bluetooth => {
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Page::Wallpaper => jobs::wallpapers(&self.link),
                    Page::Display => {
                        let _ = self.to.light.send(power::Cmd::Refresh);
                    }
                    Page::Power => (self.st.mode, self.st.plans) = (power::mode(), power::plans()),
                    Page::Storage => {
                        self.st.drives = os::stats::disks();
                        (self.st.parts, self.st.weighing) = (vec![], true);
                        jobs::weigh(&self.link);
                    }
                    _ => {}
                }
                {
                    jobs::system(&self.link, None);
                }
                let c = &self.st.cfg;
                for (f, t) in [(Field::Name, &c.general.name), (Field::Font, &c.look.font), (Field::Github, &c.feeds.github)] {
                    self.st.drafts.insert(f, TextBox::new(t));
                }
                self.st.autostart = crate::install::autostart();
                self.st.claude_ready = crate::install::claude_ready();
            }
            _ => {}
        }
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        self.close_menu();
        self.shown.tip = None;
        let Some(p) = self.shown.panel.take() else { return };
        self.stop_meeting();
        self.commit_field();
        self.set_field(None);
        self.forget_password();
        self.st.drafts.remove(&Field::Settings);
        if std::mem::take(&mut self.st.weighing) {
            jobs::stop_weighing();
        }
        if matches!(p.what, What::Welcome(_)) && !self.st.cfg.general.welcomed {
            self.set(|c| c.general.welcomed = true);
        }
        let _ = self.to.audio.send(audio::Cmd::Watch(false));
        self.focus = None;
        self.soft = false;
        self.st.offered = false;
        self.dirty |= topic::VIEW;
        self.later(Tick::Trim, 5000);
        let mine = wins::foreground();
        if back && self.before != 0 && self.screens.iter().any(|s| s.input == mine) && wins::exists(self.before) {
            wins::activate(self.before);
        }
        self.before = 0;
    }
    pub fn forget_password(&mut self) {
        self.st.wifi_ask = None;
        self.st.drafts.remove(&Field::WifiPassword);
    }
    pub fn close_menu(&mut self) {
        self.shown.sub = None;
        (self.asked, self.fly, self.enter_sub) = (None, None, false);
        self.cancel(Tick::Fly);
        if self.shown.menu.take().is_some() {
            self.st.lines.clear();
            self.focus = None;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_menu(&mut self, what: What, monitor: isize, x: f32, y: f32) {
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.focus = None;
        self.shown.sub = None;
        self.fly = None;
        self.shown.menu = Some(Panel { what, monitor, from: rect(x, y, 0.0, 0.0) });
        self.dirty |= topic::VIEW;
        if !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                if wins::foreground() != h {
                    self.before = wins::foreground();
                    self.later(Tick::Keyboard, 1);
                }
            }
        }
    }
    /// Whether this is already open, in any of its variants.
    pub fn is_open(&self, w: &What, monitor: isize) -> bool {
        self.shown.panel.as_ref().is_some_and(|p| p.monitor == monitor && (p.what == *w || matches!((&p.what, w), (What::Quick(_), What::Quick(_)))))
    }

    // Things that happen to the user.

    fn notes(&mut self, e: notify::Event) {
        match e {
            notify::Event::Denied => self.st.notes_denied = true,
            notify::Event::All(v, new) => {
                self.st.notes_denied = false;
                self.st.notes.retain(crate::phone::is);
                self.st.notes.extend(v);
                self.st.notes.sort_by_key(|n| std::cmp::Reverse(n.at));
                // Pictures of people go when their messages do.
                let notes = &self.st.notes;
                self.st.icons.borrow_mut().retain(|k, _| k.strip_prefix(FACE).is_none_or(|p| notes.iter().any(|n| n.face.as_ref().is_some_and(|f| f.path == p))));
                let fresh: Vec<_> = self.st.notes.iter().filter(|n| new.contains(&n.id) && !self.st.cfg.alerts.muted.contains(&n.aumid)).cloned().collect();
                for n in fresh.into_iter().rev() {
                    self.toast(n);
                }
            }
        }
        self.dirty |= topic::NOTES;
    }
    pub fn quiet(&self) -> bool {
        self.st.cfg.alerts.do_not_disturb || self.st.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
    /// Let the pill say something.
    pub fn toast(&mut self, n: notify::Note) {
        // The same thing said twice: by a program and by the phone, or as a balloon that Windows
        // turns into a notification.
        let text = format!("{}\n{}", n.title, n.body);
        let again = self.said.0 == text && self.said.1.elapsed() < Duration::from_secs(4);
        self.said = (text, Instant::now());
        if again || self.told_by_shot(&n.aumid) {
            return;
        }
        // The agents of T3 Code are told about by `agents`, which knows the thread.
        if self.st.cfg.alerts.agents != Agents::Off && self.st.t3().is_some_and(|a| a.id == self.st.sender(&n)) {
            return;
        }
        let secs = Duration::from_secs(self.st.cfg.alerts.seconds as u64);
        if self.st.cfg.alerts.codes {
            if let Some(d) = rancor_core::codes::find(&format!("{}\n{}", n.title, n.body)) {
                let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
                self.keep(StashKind::Code { code: d.clone(), from: from.clone() });
                self.st.code = Some(Code { digits: d, from, copied: false, until: Instant::now() + CODE });
                self.dirty |= topic::PILL;
                return;
            }
        }
        if self.st.cfg.alerts.in_pill && !self.quiet() {
            self.st.toast = Some(Toast { note: n, until: Instant::now() + secs, to: To::Sender });
            self.dirty |= topic::NOTES;
        }
    }
    /// A message of our own.
    pub fn say(&mut self, title: &str, body: &str) {
        let n = notify::Note { id: 0, app: rancor_core::APP.into(), aumid: String::new(), title: title.into(), body: body.into(), at: util::now(), face: None };
        self.st.toast = Some(Toast { note: n, until: Instant::now() + Duration::from_secs(self.st.cfg.alerts.seconds as u64), to: To::Sender });
        crate::uia::announce(self, &format!("{title} {body}"));
        self.dirty |= topic::NOTES;
    }
    fn tray(&mut self, e: tray::Event) {
        match e {
            tray::Event::Icons(v) => {
                let mut icons = self.st.icons.borrow_mut();
                icons.retain(|k, _| !k.starts_with("tray:"));
                for (i, t) in v.iter().enumerate() {
                    let b = t.image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
                    icons.insert(format!("tray:{i}"), b);
                }
                drop(icons);
                self.st.tray = v;
                self.dirty |= topic::TRAY;
            }
            tray::Event::Balloon { hwnd, title, body } => {
                let exe = self.st.tray.iter().find(|i| i.hwnd == hwnd).and_then(|i| util::process_path(tray::owner_pid(i))).unwrap_or_default();
                let id = self.st.apps.iter().find(|a| a.target.eq_ignore_ascii_case(&exe)).map_or(exe, |a| a.id.clone());
                if !self.st.cfg.alerts.muted.contains(&id) {
                    let app = self.st.app_name(&id);
                    self.toast(notify::Note { id: 0, app, aumid: id, title, body, at: util::now(), face: None });
                }
            }
        }
    }
    /// Say when a limit is nearly used up, and when it is back.
    fn limits(&mut self) {
        let now = util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used)).filter(|_| seat != Seat::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if self.st.cfg.ai.warn && !self.quiet() {
            for (name, t, w) in news {
                let what = crate::views::widgets::window_name(&w);
                let limit = |used| crate::views::bar::limit(&self.st.cfg.ai, used);
                match t {
                    Turn::NearlyOut if w.resets_at > now => {
                        self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}, {} {}", limit(w.used), tr("resets in"), rancor_core::date::span(w.resets_at - now)))
                    }
                    Turn::NearlyOut => self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}", limit(w.used))),
                    Turn::Fresh => self.say(&format!("{name}: {}", tr("limit is back")), &what),
                }
            }
        }
    }
    /// Agents have moved on. What matters most is told, unless the user is looking at T3 Code anyway.
    fn agents(&mut self, now: Option<Vec<Agent>>) {
        let was = std::mem::replace(&mut self.st.agents, now);
        self.dirty |= topic::APPS | topic::PILL;
        let (Some(was), Some(now)) = (was, &self.st.agents) else { return };
        let mut news = rancor_core::agents::news(&was, now);
        news.retain(|a| a.phase.wanted(self.st.cfg.alerts.agents));
        let Some(a) = news.into_iter().max_by_key(|a| (a.phase.waits(), a.phase == Phase::Failed)).cloned() else { return };
        let app = self.st.t3().map_or(String::new(), |a| a.id.clone());
        let looking = !app.is_empty() && self.st.owner.get(&self.st.active) == Some(&app);
        if looking || self.quiet() {
            return;
        }
        let body = [crate::views::bar::doing(a.phase), a.project.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        self.say(&a.title, &body);
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid, t.to) = ("T3 Code".into(), app, To::Thread(a.id));
        }
    }
    // New versions.

    /// The first moments of this copy. If it is an update, or one that had to be taken back, that is worth a word.
    fn arrived(&mut self) {
        let kept = file("timer.json");
        if kept.exists() {
            let t: KeptTimer = store::load(&kept);
            let _ = std::fs::remove_file(kept);
            if let Some(ms) = t.now(util::now()) {
                let left = Duration::from_millis(ms as u64);
                self.st.timer = Some(Timer { total: t.total, ends: Instant::now() + left, paused: t.paused.then_some(left), focus: t.focus });
            }
        }
        let was = self.memory.clone();
        let own = Version::own();
        let news = self.memory.begin(own);
        if self.memory != was {
            crate::install::refresh();
            let _ = store::save(&crate::update::memory_file(), &self.memory);
        }
        // Whoever has just updated may ask at once what is new. Otherwise there is no hurry, and maybe no network yet.
        self.after(Tick::Update, if news == Some(News::Updated) { 1000 } else { 40_000 });
        // By then the old copy has seen that this one is well.
        self.after(Tick::Clean, 40_000);
        let own = own.to_string();
        match news {
            Some(News::Updated) => self.say_update(&tr("Rancor is now {}").replace("{}", &own), tr("Click to see what is new")),
            Some(News::Failed(v)) => self.say_update(&tr("Rancor {} did not start").replace("{}", &v), &tr("So this is {} again").replace("{}", &own)),
            None => {}
        }
    }
    /// A word about a version; a click on it shows more.
    fn say_update(&mut self, title: &str, body: &str) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = To::Update;
            t.until += Duration::from_secs(6);
        }
    }
    pub fn look_for_update(&mut self) {
        if !self.st.update.busy() {
            self.st.update.stage = Stage::Looking;
            self.dirty |= topic::UPDATE;
            crate::update::look(&self.link);
        }
    }
    fn newest(&mut self, a: Answer) {
        let u = &mut self.st.update;
        if u.busy() {
            return;
        }
        let asked = u.stage == Stage::Looking;
        u.stage = Stage::Rest;
        match a {
            Answer::Newest(r) => (u.release, u.looked) = (Some(r), Some(util::local_now())),
            Answer::Nothing => u.looked = Some(util::local_now()),
            Answer::Silence => {
                if asked {
                    u.stage = Stage::Failed(tr("GitHub does not answer").into());
                }
                self.later(Tick::Update, 30 * 60_000);
            }
        }
        self.dirty |= topic::UPDATE;
        // Told once for each version, and not while somebody wants quiet. A later look tells it then.
        let Some(v) = self.st.update.newer().map(|r| r.version) else { return };
        let looking = asked || matches!(self.panel(), Some(What::Update));
        if (looking || !self.quiet() && !self.game) && self.memory.tell(v) {
            let _ = store::save(&crate::update::memory_file(), &self.memory);
            if looking {
                return;
            }
            self.say_update(&tr("Rancor {} is here").replace("{}", &v.to_string()), tr("Click to see what is new"));
        }
    }
    /// A timer goes on in the next copy.
    fn keep_timer(&self) {
        if let Some(t) = &self.st.timer {
            let t = KeptTimer { total: t.total, left: t.left().as_millis() as i64, at: util::now(), paused: t.paused.is_some(), focus: t.focus };
            let _ = store::save(&file("timer.json"), &t);
        }
    }

    fn timer_done(&mut self) {
        let Some(t) = self.st.timer.take() else { return };
        unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
        }
        let len = rancor_core::date::exact(t.total);
        self.say(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &len);
        self.dirty |= topic::TIMER;
    }

    // Settings and files.

    /// Change the settings and do whatever follows from the change.
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) {
        let was = self.st.cfg.clone();
        f(&mut self.st.cfg);
        self.st.cfg.repair();
        let now = self.st.cfg.clone();
        if was == now {
            return;
        }
        self.unsaved.config = true;
        self.after(Tick::Save, 400);
        if was.look != now.look || was.general.language != now.general.language {
            if was.look.font != now.look.font {
                self.gfx.shared.set_family(&now.look.font);
            }
            self.look();
            if was.look.glass != now.look.glass {
                self.wallpaper();
            }
            self.after(Tick::Restyle, 25);
        }
        let place = |c: &Config| (c.general.size, c.bar.edge, c.bar.side, c.bar.all_screens, c.bar.style);
        if place(&was) != place(&now) {
            if was.bar.style != now.bar.style {
                self.windows();
                self.after(Tick::Minute, 0);
            }
            let open = self.shown.panel.clone();
            self.start_over();
            // Stay in the settings while trying things out.
            if let Some(p) = open {
                self.open(p.what, Some(p.monitor), None);
            }
        }
        let g = |c: &Config| {
            let g = &c.general;
            (
                (c.input.clone(), c.desktop.clone()),
                (c.tiles.edges, c.tiles.keys, c.tiles.gap, c.tiles.lights),
                g.replace_taskbar,
                g.win_key,
                (g.alt_tab, g.overview),
                (g.media_keys, g.shots, g.activity_key, g.folders),
                (c.lock.on, c.lock.after),
                g.clips_key && c.feeds.clipboard,
                c.bar.reserve_space,
                c.bar.hide,
            )
        };
        if g(&was) != g(&now) {
            self.take_over();
            self.look_around();
        }
        if was.tiles != now.tiles {
            self.frames();
        }
        if was.lock != now.lock {
            self.glance();
            if was.lock.picture != now.lock.picture {
                self.sign_in();
            }
        }
        let by = |c: &Config| (c.themes.sun, c.themes.day.clone(), c.themes.night.clone());
        if by(&was) != by(&now) {
            // At once, not only when the sun rises again.
            self.st.cfg.themes.worn.clear();
            self.sun();
        }
        if was.weather.town != now.weather.town {
            self.st.weather = None;
            self.st.towns.clear();
            self.later(Tick::Weather, 0);
        }
        if was.feeds.calendars != now.feeds.calendars {
            self.st.events.clear();
            self.later(Tick::Calendars, 0);
        }
        if was.phone != now.phone {
            self.phone_changed(&was.phone);
        }
        if was.share != now.share {
            self.share_changed();
        }
        if was.home.lyrics != now.home.lyrics {
            self.dirty |= topic::MEDIA;
            self.lyrics();
        }
        if was.alerts.agents != now.alerts.agents {
            self.after(Tick::Agents, 0);
        }
        if was.ai != now.ai {
            self.after(Tick::Limits, 0);
        }
        if now.general.updates && !was.general.updates {
            self.look_for_update();
        }
        if was.feeds.github != now.feeds.github {
            self.st.github.clear();
            self.later(Tick::Github, 0);
        }
        if was.bar.pins != now.bar.pins || was.bar.hidden_apps != now.bar.hidden_apps || was.bar.recents != now.bar.recents || was.bar.minimise != now.bar.minimise {
            self.windows();
        }
        if was.bar.stacks != now.bar.stacks || was.bar.places != now.bar.places || was.bar.style != now.bar.style {
            self.shelve();
        }
        if was.island != now.island || was.bar.style != now.bar.style {
            self.watch_loads();
            self.after(Tick::Restyle, 0);
        }
        if was.bar.dots != now.bar.dots || was.bar.style != now.bar.style {
            self.after(Tick::Background, 0);
        }
        if was.bar.pins != now.bar.pins || was.bar.start_pins != now.bar.start_pins {
            crate::search::pins_changed(&mut self.st);
        }
        if was.bar.places != now.bar.places {
            self.after(Tick::Minute, 0);
        }
        if was.bar.icons != now.bar.icons || was.bar.magnify != now.bar.magnify || was.bar.growth != now.bar.growth {
            self.after(Tick::Restyle, 0);
        }
        self.dirty = topic::ALL;
    }

    pub fn save(&mut self) {
        let u = std::mem::take(&mut self.unsaved);
        let st = &self.st;
        let mut ok = true;
        if u.config {
            ok &= st.cfg.save(&file("config.toml")).is_ok();
        }
        if u.todos {
            ok &= store::save(&file("todos.json"), &st.todos).is_ok();
        }
        if u.own {
            ok &= store::save(&file("events.json"), &st.own).is_ok();
        }
        if u.stash {
            ok &= store::save(&file("stash.json"), &st.stash).is_ok();
        }
        if u.screen {
            ok &= store::save(&file("screen.json"), &st.screen).is_ok();
        }
        if u.dock {
            ok &= store::save(&file("dock.json"), &st.lately).is_ok();
        }
        if u.emoji {
            ok &= store::save(&file("emoji.json"), &st.emoji.recent).is_ok();
        }
        if u.layouts {
            ok &= store::save(&file("layouts.json"), &st.layouts).is_ok();
        }
        if !ok {
            // The disk may be full or busy; what is not written yet is not forgotten.
            self.unsaved = u;
            self.later(Tick::Save, 30_000);
        }
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }
    fn leave(&mut self) {
        self.screen_time();
        self.save();
        audio::stop_listening();
        keys::stop();
        tray::stop();
        self.intro = None;
        self.screens.clear();
        if !self.run.trial {
            arrange::stop();
            pad::stop();
            wheel::stop();
            lights::stop();
            crate::files::no_desktop();
            rancor_platform::restore();
        }
    }

    // For the parts of the program that live in other files.

    pub fn link_host(&self) -> isize {
        self.host
    }
    /// Whose keyboard it was before a panel took it, or 0.
    pub fn before(&self) -> isize {
        self.before
    }
}

/// Start the interface and stay in it until the end.
pub fn start(run: Run) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // Animations need it for as long as the thread runs.
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    // For dragging things onto the bar.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    App::new(run)?.main_loop();
    Ok(())
}
