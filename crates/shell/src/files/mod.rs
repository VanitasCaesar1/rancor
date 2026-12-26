//! Files and their preview: two programs of their own, in the same executable. They share with the
//! bar how everything looks and moves, and live in a process of their own, so that neither can take
//! the other down.
mod art;
mod browser;
mod desk;
mod drag;
mod ink;
pub mod kit;
mod look;
mod scroll;
mod win;

pub use art::app as icon;
use browser::Browser;
use desk::Desk;
use look::Look;
use rancor_compose::{Bitmap, Gfx};
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::config::{Config, Lang, MotionSpeed, MotionStyle, Theme};
use rancor_core::listing::{Item, Kind};
use rancor_core::store;
use rancor_core::tags::Tags;
use rancor_motion::{Motion, Speed, Style};
use rancor_platform::{apps, util};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use win::Ev;
use windows::core::Result;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What Windows knows the app by.
pub const ID: &str = "Rancor.Files";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Files,
    Preview,
    /// The preview, with everything to draw on a picture.
    Draw,
    /// A program asks for a file. What it wants comes as JSON.
    Ask,
    /// The desktop. How it is to be comes as JSON, or nothing when it is to go.
    Desktop,
}
/// Where a new process finds it.
const ASKED: &str = "RANCOR_ASK";

/// A window came up that may be asking for a file. If it does, ours comes in its place. Runs on a thread of its own.
pub fn instead(h: isize) {
    use rancor_platform::dialogs::{is, read, there, veil};
    use std::os::windows::process::CommandExt;
    util::thread("ask", move || {
        let since = Instant::now();
        while !is(h) {
            if since.elapsed() > Duration::from_millis(400) || !there(h) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if !veil(h, true) {
            return;
        }
        let back = || {
            veil(h, false);
        };
        let Some(a) = read(h) else { return back() };
        let json = serde_json::to_string(&a).unwrap_or_default();
        let begun = win::ask(What::Ask, &json) || std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("--ask").env(ASKED, &json).creation_flags(0).spawn()).is_ok();
        if !begun {
            return back();
        }
        // As long as it cannot be seen there has to be somebody who shows ours.
        let since = Instant::now();
        while there(h) {
            std::thread::sleep(Duration::from_millis(200));
            if !win::running() && since.elapsed() > Duration::from_secs(3) {
                back();
                return crate::win::focus(h);
            }
        }
    });
}
/// The desktop as the settings want it. Runs on a thread of its own.
pub fn desktop(d: &rancor_core::config::Asked) {
    use std::os::windows::process::CommandExt;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
    static WANTED: AtomicU32 = AtomicU32::new(0);
    let json = if d.look.on { serde_json::to_string(d).unwrap_or_default() } else { String::new() };
    let turn = WANTED.fetch_add(1, SeqCst) + 1;
    util::thread("desktop", move || {
        // What the user does quickly one after the other arrives in this order, or not at all.
        std::thread::sleep(Duration::from_millis(60));
        let mut tries = 0;
        while WANTED.load(SeqCst) == turn && tries < 4 {
            let since = Instant::now();
            if json.is_empty() {
                win::ask(What::Desktop, "");
                return;
            }
            if win::ask(What::Desktop, &json) {
                // It belongs to a process that shows other things too. When that is gone, somebody has to notice.
                let Some(p) = win::process() else { return };
                crate::guard::ended(p, Duration::from_millis(u32::MAX as u64));
            } else if let Ok(mut c) = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("--desktop").env(ASKED, &json).creation_flags(0).spawn()) {
                let _ = c.wait();
            }
            if WANTED.load(SeqCst) == turn {
                rancor_platform::desk::restore();
            }
            tries = if since.elapsed() > Duration::from_secs(300) { 0 } else { tries + 1 };
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}
/// It is to go, as we do.
pub fn no_desktop() {
    desktop(&Default::default());
}
/// Draw on a picture.
pub fn draw_on(path: &str) -> bool {
    begin(What::Draw, "--draw", path)
}

/// Show a folder, the bin or a file in its folder. `what` may also be one of the names the shell
/// has for them. False when it is none of these.
pub fn open(what: &str) -> bool {
    use rancor_platform::folder::{known, Known};
    let to = match what {
        "shell:RecycleBinFolder" => Some("bin".into()),
        "shell:Downloads" => known(Known::Downloads),
        "shell:Personal" => known(Known::Documents),
        "shell:My Pictures" => known(Known::Pictures),
        "shell:My Video" => known(Known::Videos),
        _ => std::path::Path::new(what).is_dir().then(|| what.to_string()),
    };
    to.is_some_and(|t| open_with(&t))
}
/// The same for something in its folder.
pub fn open_with(path: &str) -> bool {
    begin(What::Files, "--files", path)
}
fn begin(what: What, how: &str, path: &str) -> bool {
    use std::os::windows::process::CommandExt;
    if win::ask(what, path) {
        return true;
    }
    // A backslash before the closing quote would become part of the path.
    let slash = if path.ends_with('\\') { "\\" } else { "" };
    std::env::current_exe().and_then(|e| std::process::Command::new(e).arg(how).raw_arg(format!("\"{path}{slash}\"")).spawn()).is_ok()
}
/// Whoever runs is to end, so that the program can be replaced.
pub fn leave() {
    win::leave();
}

type Said = Box<dyn FnOnce(&mut App) + Send>;
/// How threads tell what they have found.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Said>,
    host: isize,
}
impl Link {
    pub fn send(&self, f: impl FnOnce(&mut App) + Send + 'static) {
        if self.tx.send(Box::new(f)).is_ok() {
            win::wake(self.host);
        }
    }
}

/// What windows ask of each other and of the program.
pub enum Wish {
    /// Look at one of these things of a window.
    Look(isize, Item),
    /// The preview is closed, or wants what is next to it.
    Unlook,
    Step(isize, rancor_core::listing::Step),
    Window(String),
    Close(isize),
    /// The desktop goes.
    Bare,
    /// Something that runs a message loop of its own, so it waits until nobody else is busy.
    Later(Box<dyn FnOnce()>),
}

pub enum Thumb {
    Asked,
    None,
    Here(Rc<Bitmap>),
}

type Wants = (Mutex<Vec<(String, String, u32, Kind)>>, Condvar);

/// What all windows share.
pub struct Env {
    pub gfx: Rc<Gfx>,
    pub pal: Palette,
    pub motion: Motion,
    /// Blur is wanted and possible.
    pub clear: bool,
    pub h24: bool,
    /// The desktop is ours, so a film can be its picture.
    pub desk: bool,
    pub link: Link,
    pub wishes: Vec<Wish>,
    pub tags: Tags,
    /// Goes up with every change of them.
    pub tagged: u32,
    thumbs: HashMap<String, Thumb>,
    wants: Arc<Wants>,
}
impl Env {
    /// The picture of a file, if it has one of its own. What is not there yet is asked for.
    pub fn thumb(&mut self, i: &Item, px: u32) -> Option<Rc<Bitmap>> {
        if !(i.kind.pictured() || matches!(i.kind, Kind::App | Kind::Link)) || i.name.to_lowercase().ends_with(".svg") {
            return None;
        }
        let key = format!("{}|{}|{px}", i.path, i.modified);
        match self.thumbs.get(&key) {
            Some(Thumb::Here(b)) => return Some(b.clone()),
            Some(_) => return None,
            None => {}
        }
        self.thumbs.insert(key.clone(), Thumb::Asked);
        self.wants.0.lock().unwrap().push((key, i.path.clone(), px, i.kind));
        self.wants.1.notify_one();
        None
    }
    /// Another folder: what has not been looked at yet need not be looked for.
    pub fn forget(&mut self) {
        for (k, ..) in self.wants.0.lock().unwrap().drain(..) {
            self.thumbs.remove(&k);
        }
        if self.thumbs.len() > 500 {
            self.thumbs.clear();
        }
    }
    fn tags_file() -> std::path::PathBuf {
        util::data_dir().join("tags.json")
    }
    fn tags_changed(&mut self) {
        self.tagged += 1;
        let _ = store::save(&Self::tags_file(), &self.tags);
    }
    /// Mark these, or take the mark off.
    pub fn tag(&mut self, paths: &[String], tag: usize, on: bool) {
        for p in paths {
            self.tags.set(p, tag, on, || rancor_platform::folder::identity(p));
        }
        self.tags_changed();
    }
    /// Something was moved by us: from where to where.
    pub fn moved(&mut self, pairs: &[(String, String)]) {
        let mut any = false;
        for (a, b) in pairs {
            any |= self.tags.moved(a, b);
        }
        if any {
            self.tags_changed();
        }
    }
    /// Look for what has marks and was moved by somebody else. On a thread, as a disk may sleep.
    pub fn mend(&mut self) {
        let all = self.tags.all();
        if all.is_empty() {
            return;
        }
        let link = self.link.clone();
        util::thread("tags", move || {
            use rancor_platform::folder::{identity, whereabouts};
            let (mut moved, mut known, mut gone) = (vec![], vec![], vec![]);
            for (path, id) in all {
                match identity(&path) {
                    // Programs that save by writing a new file and renaming it give it a new number.
                    Some(now) => {
                        if id != Some(now) {
                            known.push((path, now));
                        }
                    }
                    None => match id.and_then(|i| whereabouts(i, &path)) {
                        // In the bin it keeps its place here, for the case that it comes back.
                        Some(to) if to.to_lowercase().contains(r"\$recycle.bin\") => {}
                        Some(to) => moved.push((path, to)),
                        // The disk is there and the file is not.
                        None if id.is_some_and(|i| path.get(..3).and_then(identity).is_some_and(|r| r.0 == i.0)) => gone.push(path),
                        None => {}
                    },
                }
            }
            if !(moved.is_empty() && known.is_empty() && gone.is_empty()) {
                link.send(move |a| {
                    let e = &mut a.env;
                    moved.iter().for_each(|(a, b)| _ = e.tags.moved(a, b));
                    known.into_iter().for_each(|(p, i)| _ = e.tags.known(&p, i));
                    gone.iter().for_each(|p| _ = e.tags.forget(p));
                    e.tags_changed();
                });
            }
        });
    }
    pub fn later(&mut self, f: impl FnOnce() + 'static) {
        self.wishes.push(Wish::Later(Box::new(f)));
    }
}
fn start_painters(link: &Link, wants: &Arc<Wants>) {
    for _ in 0..2 {
        let (link, wants) = (link.clone(), wants.clone());
        util::thread("thumbs", move || loop {
            let (key, path, px, kind) = {
                let mut w = wants.0.lock().unwrap();
                loop {
                    // The last one asked for is the one being looked at.
                    match w.pop() {
                        Some(x) => break x,
                        None => w = wants.1.wait(w).unwrap(),
                    }
                }
            };
            let p = if matches!(kind, Kind::App | Kind::Link) { apps::icon(&path, px as i32) } else { apps::thumbnail(&path, px as i32) };
            link.send(move |a| {
                let t = p.map_or(Thumb::None, |p| Thumb::Here(Bitmap::new(p.w, p.h, p.bgra)));
                if let Some(old) = a.env.thumbs.get_mut(&key) {
                    *old = t;
                    a.browsers.iter_mut().for_each(|b| b.pictured(&path));
                    if let Some(d) = &mut a.desk {
                        d.pictured(&path);
                    }
                }
            });
        });
    }
}

pub struct App {
    pub env: Env,
    pub browsers: Vec<Browser>,
    pub look: Option<Look>,
    pub desk: Option<Desk>,
    said: Receiver<Said>,
    painted: Instant,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<(isize, Ev)>> = const { RefCell::new(VecDeque::new()) };
}

/// Something happened to a window. It is dealt with at once, unless something else is being dealt with.
pub fn event(h: isize, e: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back((h, e)));
    pump();
}
pub fn woken() {
    pump();
}
pub fn gone(h: isize) {
    drag::refuse(h);
}
fn pump() {
    loop {
        let later = APP.with(|a| {
            let Ok(mut a) = a.try_borrow_mut() else { return vec![] };
            let Some(a) = a.as_mut() else { return vec![] };
            a.work()
        });
        if later.is_empty() {
            return;
        }
        // These read messages on their own, and end up here again while they do.
        later.into_iter().for_each(|f| f());
    }
}

impl App {
    fn work(&mut self) -> Vec<Box<dyn FnOnce()>> {
        let mut later = vec![];
        loop {
            while let Ok(f) = self.said.try_recv() {
                f(self);
            }
            let Some((h, e)) = QUEUE.with_borrow_mut(|q| q.pop_front()) else { break };
            if e == Ev::Settings {
                self.env.pal = Palette::new(true, rgb(0), 0.5);
                look_up(&mut self.env);
                self.browsers.iter_mut().for_each(|b| b.restyle(&self.env));
                if let Some(l) = &mut self.look {
                    l.restyle(&self.env);
                }
                if let Some(d) = &mut self.desk {
                    d.restyle(&self.env);
                }
                continue;
            }
            if let Ev::Ask(what, path) = e {
                self.asked(what, &path);
                self.wishes(&mut later);
                continue;
            }
            let r = if let Some(b) = self.browsers.iter_mut().find(|b| b.h() == h) {
                b.event(&mut self.env, e)
            } else if let Some(l) = self.look.as_mut().filter(|l| l.h() == h) {
                l.event(&mut self.env, e)
            } else if let Some(d) = self.desk.as_mut().filter(|d| d.h() == h) {
                d.event(&mut self.env, e)
            } else {
                Ok(())
            };
            if let Err(e) = r {
                eprintln!("{e}");
            }
            self.wishes(&mut later);
        }
        self.wishes(&mut later);
        if self.env.gfx.recover() {
            self.browsers.iter_mut().for_each(|b| b.restyle(&self.env));
        }
        // A wheel turned fast says so more often than any screen can show.
        if self.painted.elapsed() < Duration::from_millis(10) && win::busy() {
            win::soon(self.env.link.host);
            return later;
        }
        self.painted = Instant::now();
        for b in &mut self.browsers {
            let _ = b.paint(&mut self.env);
        }
        if let Some(l) = &mut self.look {
            let _ = l.paint(&mut self.env);
        }
        if let Some(d) = &mut self.desk {
            let _ = d.paint(&mut self.env);
        }
        later
    }
    fn wishes(&mut self, later: &mut Vec<Box<dyn FnOnce()>>) {
        while !self.env.wishes.is_empty() {
            for w in std::mem::take(&mut self.env.wishes) {
                match w {
                    Wish::Later(f) => later.push(f),
                    Wish::Look(owner, i) => {
                        if let Some(l) = &mut self.look {
                            if !l.busy() {
                                let _ = l.show(&mut self.env, i);
                            }
                        } else {
                            self.look = Look::new(&mut self.env, i, Some(owner)).ok();
                        }
                    }
                    Wish::Unlook => {
                        if let Some(l) = self.look.take() {
                            let (h, owner) = (l.h(), l.owner);
                            drop(l);
                            win::destroy(h);
                            match owner {
                                Some(o) if self.browsers.iter().any(|b| b.h() == o) || self.desk.as_ref().is_some_and(|d| d.h() == o) => crate::win::focus(o),
                                _ => {}
                            }
                        }
                    }
                    Wish::Step(owner, s) => {
                        if let Some(b) = self.browsers.iter_mut().find(|b| b.h() == owner) {
                            if let Some(i) = b.step(&self.env, s) {
                                self.env.wishes.push(Wish::Look(owner, i));
                            }
                        } else if let Some(d) = self.desk.as_mut().filter(|d| d.h() == owner) {
                            if let Some(i) = d.step(s) {
                                self.env.wishes.push(Wish::Look(owner, i));
                            }
                        }
                    }
                    Wish::Bare => {
                        self.env.desk = false;
                        if let Some(d) = self.desk.take() {
                            let h = d.h();
                            drop(d);
                            win::destroy(h);
                        }
                    }
                    Wish::Window(p) => self.window(&p),
                    Wish::Close(h) => {
                        self.browsers.retain(|b| b.h() != h);
                        if let Some(l) = self.look.as_mut().filter(|l| l.owner == Some(h)) {
                            if l.busy() {
                                l.owner = None;
                            } else {
                                self.env.wishes.push(Wish::Unlook);
                            }
                        }
                        win::destroy(h);
                    }
                }
            }
        }
        if self.browsers.is_empty() && self.look.is_none() && self.desk.is_none() {
            unsafe { PostQuitMessage(0) };
        }
    }
    fn asked(&mut self, what: What, path: &str) {
        if what == What::Ask {
            return self.answer(path);
        }
        if what == What::Desktop {
            return self.set_desk(path);
        }
        if what != What::Files {
            let Some(i) = rancor_platform::folder::one(path) else { return };
            // Nobody loses what they are drawing because of another picture.
            if self.look.as_ref().is_some_and(|l| l.busy()) {
                return self.look.as_ref().unwrap().front();
            }
            match &mut self.look {
                Some(l) => {
                    l.owner = None;
                    let _ = l.show(&mut self.env, i);
                    l.front();
                }
                None => self.look = Look::new(&mut self.env, i, None).ok(),
            }
            if let Some(l) = self.look.as_mut().filter(|_| what == What::Draw) {
                l.draw_soon();
            }
        } else if let Some(b) = self.browsers.iter().find(|b| b.shows(path)) {
            b.front();
        } else {
            self.window(path);
        }
    }
    /// `json`: what a program wants.
    fn answer(&mut self, json: &str) {
        let Ok(a) = serde_json::from_str::<rancor_core::ask::Ask>(json) else { return };
        let (h, at) = (a.window, browser::begin(&a));
        match Browser::new(&mut self.env, &at, Some(a)) {
            Ok(b) => self.browsers.push(b),
            Err(e) => {
                eprintln!("{e}");
                rancor_platform::dialogs::veil(h, false);
            }
        }
    }
    /// `json`: how the desktop is to be, or nothing.
    fn set_desk(&mut self, json: &str) {
        let Ok(look) = serde_json::from_str::<rancor_core::config::Asked>(json) else { return self.env.wishes.push(Wish::Bare) };
        look_up(&mut self.env);
        match &mut self.desk {
            Some(d) => d.wear(&mut self.env, look),
            None => match Desk::new(&mut self.env, look) {
                Ok(d) => {
                    self.desk = Some(d);
                    self.env.desk = true;
                }
                Err(e) => {
                    eprintln!("{e}");
                    rancor_platform::desk::restore();
                }
            },
        }
    }
    pub fn desk(&mut self) -> Option<(&mut Desk, &mut Env)> {
        self.desk.as_mut().map(|d| (d, &mut self.env))
    }
    fn window(&mut self, path: &str) {
        match Browser::new(&mut self.env, path, None) {
            Ok(b) => self.browsers.push(b),
            Err(e) => eprintln!("{e}"),
        }
    }
    pub fn browser(&mut self, h: isize) -> Option<(&mut Browser, &mut Env)> {
        self.browsers.iter_mut().find(|b| b.h() == h).map(|b| (b, &mut self.env))
    }
}

/// How everything looks: as the settings of the bar say.
fn look_up(e: &mut Env) {
    let sys = util::system_look();
    let cfg = Config::load(&util::data_dir().join("config.toml"));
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
    let blue = if dark { rgb(0x3b9cff) } else { rgb(0x0a6fe0) };
    e.pal = Palette::new(dark, Color::parse(&cfg.look.accent).unwrap_or(blue), cfg.look.tint);
    e.motion = Motion {
        style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
        speed: match cfg.look.speed {
            MotionSpeed::Relaxed => Speed::Relaxed,
            MotionSpeed::Normal => Speed::Normal,
            MotionSpeed::Snappy => Speed::Snappy,
        },
        reduced: !sys.animations,
    };
    e.clear = sys.transparency && cfg.look.glass.settled(rancor_platform::system::modest()) == rancor_core::config::Glass::Live;
    e.h24 = sys.h24;
    e.gfx.shared.set_family(&cfg.look.font);
}

/// `--files [folder or file]`, `--preview file` or `--draw file`.
pub fn start(what: What, path: &str) -> Result<()> {
    let full = |p: &str| if matches!(p, "" | "bin" | "recents") { p.to_string() } else { std::path::absolute(p).map_or(p.into(), |p| p.to_string_lossy().into_owned()) };
    // Of `"C:\\"` a program is given `C:"`.
    let path = &full(&path.strip_suffix('"').map_or(path.to_string(), |p| format!("{p}\\")));
    if !matches!(what, What::Ask | What::Desktop) && win::ask(what, path) {
        return Ok(());
    }
    unsafe { windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&windows::core::HSTRING::from(ID))? };
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
    let _queue = unsafe { CreateDispatcherQueueController(options)? };
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    win::register()?;
    let (tx, said) = channel();
    let link = Link { tx, host: win::host()? };
    let wants: Arc<Wants> = Arc::new((Mutex::new(vec![]), Condvar::new()));
    start_painters(&link, &wants);
    let mut env = Env {
        gfx: Gfx::new()?,
        pal: Palette::new(true, rgb(0x3b9cff), 0.5),
        motion: Motion::default(),
        clear: true,
        h24: true,
        desk: false,
        link,
        wishes: vec![],
        tags: store::load(&Env::tags_file()),
        tagged: 0,
        thumbs: HashMap::new(),
        wants,
    };
    look_up(&mut env);
    env.mend();
    let mut app = App { env, browsers: vec![], look: None, desk: None, said, painted: Instant::now() };
    if what == What::Ask {
        app.answer(&std::env::var(ASKED).unwrap_or_default());
        if app.browsers.is_empty() {
            return Ok(());
        }
    } else if what == What::Desktop {
        app.set_desk(&std::env::var(ASKED).unwrap_or_default());
        if app.desk.is_none() {
            return Ok(());
        }
    } else if what != What::Files {
        let i = rancor_platform::folder::one(path).ok_or(windows::Win32::Foundation::E_INVALIDARG)?;
        let mut l = Look::new(&mut app.env, i, None)?;
        if what == What::Draw {
            l.draw_soon();
        }
        app.look = Some(l);
    } else {
        app.browsers.push(Browser::new(&mut app.env, path, None)?);
    }
    APP.set(Some(app));
    pump();
    let mut m = MSG::default();
    unsafe {
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    // The windows go before the threads that draw for them.
    APP.set(None);
    Ok(())
}
