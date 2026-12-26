//! The desktop: icons that stay where they are put, stacks of a kind, a glass menu, and a film as its picture.
//! It lies over the desktop of Windows, whose icons are out of sight meanwhile.
use super::browser::{bundle, came, chosen_ink, dots, draw_picture, same, two_lines, went};
use super::kit::{self, entry, style, sub, tick, Did, Entry, Menu};
use super::win::{Button, Ev, Stage};
use super::{drag, Env, Wish};
use crate::ui::g;
use crate::win::{call, capture, held, Call};
use rancor_compose::glass::{fade, scale};
use rancor_compose::parts::{glide, Caret, Frame};
use rancor_compose::{Align, Bitmap, Layer, Painter};
use rancor_core::color::Color;
use rancor_core::config::{Asked, Desktop};
use rancor_core::desk::{self, Pile, Room, Slot, Thing};
use rancor_core::edit::TextBox;
use rancor_core::i18n::{plural, tr};
use rancor_core::listing::{allowed, free_name, sort, typed, By, Item, Kind, Order, Step};
use rancor_core::tags::TAGS;
use rancor_core::{color::rgb, rect, store, Rect};
use rancor_platform::folder::{self, Done, Job, Known, Watch};
use rancor_platform::offers::{self, Offer, Offers};
use rancor_platform::{apps, clipboard, util};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::UI::Composition::*;

const BIN: &str = "shell:RecycleBinFolder";
const TEXT: f32 = 12.5;

#[derive(Clone, Debug, PartialEq)]
enum Do {
    Open,
    Look,
    OpenWith,
    Reveal,
    Cut,
    Copy,
    Paste,
    CopyPath,
    Rename,
    Pack,
    Unpack,
    Tag(usize),
    Properties,
    More,
    Offer(u32),
    Bin,
    Erase,
    NewFolder,
    Tidy(By),
    Say(Call),
    Terminal,
    Undo,
    All,
    /// What is chosen becomes the picture of the desktop.
    Wall,
    NoFilm,
    EmptyBin,
}

enum Press {
    /// On something that was chosen already.
    Thing(usize, bool),
    Band((f32, f32), BTreeSet<usize>),
    Text(Rect, f32),
}

/// Everything that decides how an icon looks; painted again only when any of it is different.
#[derive(Clone, PartialEq)]
struct Face {
    name: [String; 2],
    pics: Vec<(Kind, usize, bool)>,
    tags: u8,
    on: bool,
    cut: bool,
    named: bool,
    open: bool,
    drop: bool,
    size: f32,
    scale: f32,
}
struct Cell {
    layer: Layer,
    face: Option<Face>,
    at: Slot,
}

struct Film {
    player: MediaPlayer,
    _surface: MediaPlayerSurface,
    visual: SpriteVisual,
    on: bool,
}

pub struct Desk {
    s: Stage,
    look: Desktop,
    /// Where widgets lie.
    busy: Vec<[i32; 4]>,
    dirs: Vec<String>,
    /// Beside the bars.
    free: Rect,
    room: Room,
    ground: ContainerVisual,
    icons: ContainerVisual,
    band: Frame,
    field: Layer,
    caret: Caret,
    film: Option<Film>,
    menu: Option<Menu<Do>>,
    gone: Vec<Menu<Do>>,
    offers: Option<(u64, Offers)>,

    items: Vec<Item>,
    things: Vec<Thing>,
    /// What each of them is known by.
    keys: Vec<String>,
    at: Vec<Slot>,
    cells: HashMap<String, Cell>,
    leaving: Vec<Layer>,
    open: Vec<Pile>,
    kept: BTreeMap<String, Slot>,
    picks: BTreeSet<usize>,
    lead: Option<usize>,
    full: bool,

    want: Option<(Vec<String>, bool)>,
    news: Option<(Instant, HashSet<String>)>,
    /// Where things that are on their way here are to lie.
    aim: Option<Slot>,
    undo: Vec<Job>,
    cut: Vec<String>,
    edit: Option<(String, TextBox)>,
    text_at: (Rect, f32),
    press: Option<Press>,
    from: (f32, f32),
    /// Where the icons that are carried were taken.
    grip: Option<(f32, f32)>,
    drop_on: Option<usize>,
    typed: (String, Option<Instant>),
    tagged: u32,
    turn: u64,
    ready: bool,
    dirty: bool,
    /// How often the order of the windows is looked at again.
    looks: u8,
    _watch: Vec<Watch>,
}

fn file() -> std::path::PathBuf {
    util::data_dir().join("desk.json")
}

impl Desk {
    pub fn new(e: &mut Env, Asked { look, busy }: Asked) -> Result<Desk> {
        let mut s = Stage::desk(&e.gfx)?;
        let free = s.spread();
        let c = &e.gfx.compositor;
        // For tests another folder can stand in for the desktop.
        let dirs = match std::env::var("RANCOR_DESK") {
            Ok(d) => vec![d],
            _ => {
                let public = std::env::var("PUBLIC").map(|p| format!("{p}\\Desktop")).ok();
                folder::known(Known::Desktop).into_iter().chain(public).filter(|d| Path::new(d).is_dir()).collect()
            }
        };
        let mut d = Desk {
            look,
            busy,
            dirs,
            free,
            room: Room { area: free, cell: (108.0, 118.0), right: true, busy: vec![] },
            ground: c.CreateContainerVisual()?,
            icons: c.CreateContainerVisual()?,
            band: Frame::new(&e.gfx, (1.0, 1.0), 0.0, Color::WHITE.alpha(0.16))?,
            field: e.gfx.layer()?,
            caret: Caret::new(&e.gfx, e.pal.accent)?,
            film: None,
            menu: None,
            gone: vec![],
            offers: None,
            items: vec![],
            things: vec![],
            keys: vec![],
            at: vec![],
            cells: HashMap::new(),
            leaving: vec![],
            open: vec![],
            kept: store::load(&file()),
            picks: BTreeSet::new(),
            lead: None,
            full: false,
            want: None,
            news: None,
            aim: None,
            undo: vec![],
            cut: vec![],
            edit: None,
            text_at: Default::default(),
            press: None,
            from: (0.0, 0.0),
            grip: None,
            drop_on: None,
            typed: (String::new(), None),
            tagged: e.tagged,
            turn: 0,
            ready: false,
            dirty: true,
            looks: 0,
            _watch: vec![],
            s,
        };
        for v in [&d.ground.cast::<Visual>()?, &d.icons.cast()?, &d.band.visual.cast()?, &d.field.visual.cast()?, &d.caret.visual.cast()?] {
            kit::above(&d.s.root, v)?;
        }
        d.measure()?;
        drag::accept(d.h());
        for dir in d.dirs.clone() {
            let link = e.link.clone();
            let w = folder::watch(&dir, move || {
                link.send(|a| {
                    if let Some((d, e)) = a.desk() {
                        d.ask(e);
                    }
                });
            });
            d._watch.extend(w);
        }
        d.ask(e);
        d.show_film(e)?;
        d.s.lie();
        Ok(d)
    }
    pub fn h(&self) -> isize {
        self.s.h
    }
    /// The settings have changed.
    pub fn wear(&mut self, e: &mut Env, Asked { look, busy }: Asked) {
        let moved = std::mem::replace(&mut self.busy, busy) != self.busy;
        if self.look == look && !moved {
            return;
        }
        let film = look.live != self.look.live;
        self.look = look;
        let _ = self.measure();
        self.arrange();
        if film {
            let _ = self.show_film(e);
        }
        self.watch_film();
    }
    pub fn restyle(&mut self, e: &Env) {
        self.cells.values_mut().for_each(|c| c.face = None);
        if let Ok(c) = Caret::new(&e.gfx, e.pal.accent) {
            let _ = self.s.root.Children().and_then(|k| k.Remove(&self.caret.visual));
            let _ = kit::above(&self.s.root, &c.visual);
            self.caret = c;
        }
        self.dirty = true;
    }
    fn icon(&self) -> f32 {
        self.look.size as f32
    }
    fn measure(&mut self) -> Result<()> {
        self.free = self.s.spread();
        let k = self.s.scale;
        for v in [&self.icons.cast::<Visual>()?, &self.ground.cast()?, &self.band.visual.cast()?] {
            v.SetSize(windows_numerics::Vector2 { X: self.s.w * k, Y: self.s.hgt * k })?;
        }
        // Bars that lie over windows keep no place for themselves, but nothing should be hidden behind them.
        let f = self.free;
        let (top, low) = ((36.0 - f.y).max(6.0), (92.0 - (self.s.hgt - f.bottom())).max(6.0));
        let area = rect(f.x + 8.0, f.y + top, f.w - 16.0, f.h - top - low);
        let size = self.icon();
        self.room = Room {
            area,
            cell: ((size + 40.0).max(92.0), size + 54.0),
            right: self.look.right,
            busy: self.busy.iter().map(|[x, y, w, h]| rect(*x as f32 / k, *y as f32 / k, *w as f32 / k, *h as f32 / k)).collect(),
        };
        if let Some(f) = &self.film {
            f.visual.SetSize(windows_numerics::Vector2 { X: self.s.w * k, Y: self.s.hgt * k })?;
        }
        self.dirty = true;
        Ok(())
    }

    // What lies there.

    fn ask(&mut self, e: &Env) {
        let (dirs, link) = (self.dirs.clone(), e.link.clone());
        self.turn += 1;
        let t = self.turn;
        // Windows says here whether the bin is to be on the desktop.
        let bin = std::env::var_os("RANCOR_DESK").is_none()
            && util::reg_u32(
                windows::Win32::System::Registry::HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel",
                "{645FF040-5081-101B-9F08-00AA002F954E}",
            ) != Some(1);
        util::thread("list", move || {
            let mut v: Vec<Item> = dirs.iter().flat_map(|d| folder::list(d).unwrap_or_default()).filter(|i| !i.hidden).collect();
            sort(&mut v, Order { by: By::Name, down: false });
            if bin {
                v.push(Item { name: tr("Recycle Bin").into(), path: BIN.into(), kind: Kind::Other, size: 0, modified: 0, added: 0, hidden: false, from: None });
            }
            let full = bin && util::bin_full();
            link.send(move |a| {
                if let Some((d, _)) = a.desk().filter(|(d, _)| d.turn == t) {
                    d.full = full;
                    if let Some(p) = d.news.as_ref().and_then(|n| came(n, &v)) {
                        d.want = Some((vec![p], true));
                        d.news = None;
                    }
                    let first = !std::mem::replace(&mut d.ready, true);
                    d.items = v;
                    d.arrange();
                    if first {
                        // Not a moment without icons: those of Windows go when ours are there.
                        if std::env::var_os("RANCOR_DESK").is_none() {
                            rancor_platform::desk::veil();
                        }
                    }
                }
            });
        });
    }
    fn key_of(&self, t: Thing) -> String {
        match t {
            Thing::One(i) => desk::key(&self.items[i].path),
            Thing::Pile(p, ..) => format!("*{p:?}"),
        }
    }
    fn item(&self, n: usize) -> Option<&Item> {
        match self.things.get(n)? {
            Thing::One(i) => self.items.get(*i),
            _ => None,
        }
    }
    /// Choose what is seen, and where, and keep what is chosen.
    fn arrange(&mut self) {
        let there = self.want.as_ref().is_some_and(|(v, _)| self.items.iter().any(|i| v.iter().any(|p| same(p, &i.path))));
        let came = there.then(|| self.want.take()).flatten();
        let chosen: Vec<String> = match &came {
            Some((v, _)) => v.iter().map(|p| desk::key(p)).collect(),
            None => self.picks.iter().filter_map(|n| self.keys.get(*n)).cloned().collect(),
        };
        self.things = if self.look.stacks { desk::stacked(&self.items, &self.open) } else { (0..self.items.len()).map(Thing::One).collect() };
        let keys: Vec<String> = self.things.iter().map(|t| self.key_of(*t)).collect();
        if self.look.stacks {
            self.at = (0..keys.len()).map(|i| self.room.nth(i)).collect();
        } else {
            if let (Some(to), Some((v, _))) = (self.aim.take(), &came) {
                // What was dropped here lies where it was let go.
                let taken: HashSet<Slot> = self.kept.values().copied().collect();
                let mut at = vec![to; v.len()];
                let n = at.len();
                let all: Vec<usize> = (0..n).collect();
                at.extend(taken);
                desk::carry(&mut at, &all, (0, 0), &self.room);
                for (p, s) in v.iter().zip(at) {
                    self.kept.insert(desk::key(p), s);
                }
            }
            self.at = desk::settle(&keys, &self.kept, &self.room);
            let new: BTreeMap<String, Slot> = keys.iter().cloned().zip(self.at.iter().copied()).collect();
            // A smaller screen for a while does not make it forget where things were.
            let known = |k: &String| self.kept.contains_key(k);
            if new.keys().any(|k| !known(k)) || self.kept.keys().any(|k| !new.contains_key(k)) {
                let mut kept = new.clone();
                kept.iter_mut().for_each(|(k, s)| *s = self.kept.get(k).copied().unwrap_or(*s));
                self.kept = kept;
                self.save();
            }
        }
        self.picks = keys.iter().enumerate().filter(|(_, k)| chosen.contains(k)).map(|x| x.0).collect();
        self.lead = self.picks.first().copied();
        if self.edit.as_ref().is_some_and(|(p, _)| !self.items.iter().any(|i| same(&i.path, p))) {
            self.edit = None;
        }
        self.keys = keys;
        self.dirty = true;
        if came.is_some_and(|c| c.1) {
            self.rename();
        }
    }
    fn save(&self) {
        let _ = store::save(&file(), &self.kept);
    }

    /// The items that are chosen; of a stack all that is in it.
    fn chosen(&self) -> Vec<&Item> {
        let mut out: Vec<&Item> = vec![];
        for n in &self.picks {
            match self.things.get(*n) {
                Some(Thing::One(i)) => out.extend(self.items.get(*i)),
                Some(Thing::Pile(p, _, false)) => out.extend(desk::top(&self.items, *p, usize::MAX).into_iter().map(|i| &self.items[i])),
                _ => {}
            }
        }
        out.retain(|i| i.path != BIN);
        out
    }
    fn paths(&self) -> Vec<String> {
        self.chosen().into_iter().map(|i| i.path.clone()).collect()
    }
    fn on_bin(&self) -> bool {
        self.picks.len() == 1 && self.picks.first().and_then(|n| self.item(*n)).is_some_and(|i| i.path == BIN)
    }
    pub fn pictured(&mut self, _: &str) {
        self.dirty = true;
    }
    /// Where the picture of a thing is, and the whole of it with its name.
    fn rects(&self, n: usize) -> (Rect, Rect) {
        let r = self.room.of(self.at[n]);
        let s = self.icon();
        let pic = rect(r.cx() - s / 2.0, r.y + 6.0, s, s);
        (pic, rect(r.x + 6.0, pic.bottom() + 5.0, r.w - 12.0, 36.0))
    }
    fn under(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.things.len()).rev().find(|n| {
            let (pic, name) = self.rects(*n);
            let two = self.cells.get(&self.keys[*n]).and_then(|c| c.face.as_ref()).is_some_and(|f| !f.name[1].is_empty());
            pic.inset(-5.0, -5.0).contains(x, y) || rect(name.x, name.y - 4.0, name.w, if two { 38.0 } else { 21.0 }).contains(x, y)
        })
    }
    fn pick(&mut self, v: BTreeSet<usize>, lead: Option<usize>) {
        if self.picks != v {
            self.dirty = true;
        }
        self.picks = v;
        self.lead = lead;
    }
    pub fn step(&mut self, s: Step) -> Option<Item> {
        let n = desk::step(&self.at, self.lead, s, self.room.right)?;
        self.pick([n].into(), Some(n));
        self.item(n).filter(|i| i.path != BIN).cloned()
    }

    // What can be done.

    fn work(&mut self, e: &Env, j: Job, name: bool) {
        let link = e.link.clone();
        folder::work(self.h(), j, move |d: Done| {
            link.send(move |a| {
                if let Some((x, e)) = a.desk() {
                    let went = went(&d.undo);
                    e.moved(&went);
                    for (from, to) in went {
                        // Under another name it stays where it is.
                        if let Some(s) = x.kept.get(&desk::key(&from)).copied() {
                            x.kept.insert(desk::key(&to), s);
                        }
                    }
                    x.undo.extend(d.undo);
                    if !d.made.is_empty() {
                        x.want = Some((d.made, name));
                    }
                    x.ask(e);
                }
            });
        });
    }
    fn unfold(&mut self, p: Pile) {
        match self.open.iter().position(|x| *x == p) {
            Some(i) => drop(self.open.remove(i)),
            None => self.open.push(p),
        }
        self.picks.clear();
        self.arrange();
    }
    fn open(&mut self, e: &mut Env) {
        if let Some(Thing::Pile(p, ..)) = self.lead.and_then(|n| self.things.get(n)).copied().filter(|_| self.picks.len() == 1) {
            return self.unfold(p);
        }
        if self.on_bin() {
            return e.wishes.push(Wish::Window("bin".into()));
        }
        for i in self.chosen().into_iter().cloned().collect::<Vec<_>>() {
            let to = if i.kind == Kind::Link { apps::link_target(&i.path).filter(|t| Path::new(t).is_dir()) } else { i.folder().then(|| i.path.clone()) };
            match to {
                Some(d) => e.wishes.push(Wish::Window(d)),
                None => util::thread("open", move || _ = util::open(&i.path)),
            }
        }
    }
    fn rename(&mut self) {
        let [i] = self.chosen()[..] else { return };
        let mut t = TextBox::new(i.shown());
        let n = i.shown();
        let stem = if i.folder() || i.kind == Kind::Link { n.chars().count() } else { n.rfind('.').filter(|n| *n > 0).map_or(n.chars().count(), |at| n[..at].chars().count()) };
        (t.anchor, t.caret) = (0, stem);
        self.edit = Some((i.path.clone(), t));
        self.dirty = true;
    }
    fn finish(&mut self, e: &Env) {
        let Some((p, t)) = self.edit.take() else { return };
        self.dirty = true;
        let old = Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut new = t.text.trim().trim_end_matches('.').to_string();
        if let Some(i) = self.items.iter().find(|i| i.path == p && i.kind == Kind::Link) {
            // Its ending is not shown, so it cannot be changed by mistake.
            new.push_str(&i.name[i.shown().len()..]);
        }
        if new != old && allowed(&new) {
            self.work(e, Job::Rename(p, new), false);
        }
    }
    fn act(&mut self, e: &mut Env, a: Do) -> Result<()> {
        let h = self.h();
        let Some(home) = self.dirs.first().cloned() else { return Ok(()) };
        match a {
            Do::Open => self.open(e),
            Do::Look => {
                if let Some(i) = self.lead.and_then(|n| self.item(n)).filter(|i| i.path != BIN) {
                    e.wishes.push(Wish::Look(h, i.clone()));
                }
            }
            Do::Reveal => {
                if let Some(i) = self.chosen().first() {
                    e.wishes.push(Wish::Window(i.path.clone()));
                }
            }
            Do::Copy | Do::Cut => {
                let v = self.paths();
                if !v.is_empty() && clipboard::put_files(h, &v, a == Do::Cut) {
                    self.cut = if a == Do::Cut { v } else { vec![] };
                    self.dirty = true;
                }
            }
            Do::Paste => {
                if let Some((v, cut)) = clipboard::files(h) {
                    self.work(e, if cut { Job::Move(v, home) } else { Job::Copy(v, home) }, false);
                    if cut {
                        clipboard::clear(h);
                        self.cut.clear();
                    }
                }
            }
            Do::CopyPath => {
                let mut v = self.paths();
                if v.is_empty() {
                    v.push(home);
                }
                clipboard::write(h, &clipboard::Clip::Text(v.join("\r\n")));
            }
            Do::Rename => self.rename(),
            Do::NewFolder => {
                self.aim = Some(self.room.at(self.from.0, self.from.1));
                let name = free_name(tr("New folder"), "", |n| Path::new(&home).join(n).exists());
                self.work(e, Job::NewFolder(home, name), true);
            }
            Do::Pack => {
                let v = self.paths();
                if let Some(f) = v.first() {
                    let stem = if v.len() == 1 { util::file_stem(f) } else { tr("Archive").into() };
                    let to = Path::new(&home).join(free_name(&stem, "zip", |n| Path::new(&home).join(n).exists()));
                    self.work(e, Job::Pack(v, to.to_string_lossy().into_owned()), false);
                }
            }
            Do::Unpack => {
                for f in self.paths() {
                    if let Some(d) = Path::new(&f).parent() {
                        let to = d.join(free_name(&util::file_stem(&f), "", |n| d.join(n).exists()));
                        self.work(e, Job::Unpack(f, to.to_string_lossy().into_owned()), false);
                    }
                }
            }
            Do::Bin | Do::Erase => {
                let v = self.paths();
                if !v.is_empty() {
                    self.work(e, if a == Do::Erase { Job::Erase(v) } else { Job::Bin(v) }, false);
                }
            }
            Do::EmptyBin => {
                let link = e.link.clone();
                util::thread("bin", move || {
                    util::ask_empty_bin(h);
                    link.send(|a| {
                        if let Some((d, e)) = a.desk() {
                            d.ask(e);
                        }
                    });
                });
            }
            Do::Undo => {
                if let Some(j) = self.undo.pop() {
                    let n = self.undo.len();
                    self.work(e, j, false);
                    // Undoing is not something to undo again.
                    self.undo.truncate(n);
                }
            }
            Do::Properties | Do::OpenWith => {
                let mut v = self.paths();
                if v.is_empty() {
                    v.push(home);
                }
                let verb = if a == Do::Properties { "properties" } else { "openas" };
                e.later(move || _ = folder::verb(h, &v, verb));
            }
            Do::More => {
                let v = self.paths();
                let (x, y) = util::cursor();
                e.later(move || _ = folder::menu(h, &v, x, y));
            }
            Do::Offer(n) => {
                if let Some((_, o)) = self.offers.take() {
                    let (x, y) = util::cursor();
                    if self.picks.is_empty() {
                        self.news = Some((Instant::now(), self.items.iter().map(|i| i.path.clone()).collect()));
                        self.aim = Some(self.room.at(self.from.0, self.from.1));
                    }
                    o.choose(n, x, y);
                }
            }
            Do::Tag(n) => {
                let v = self.paths();
                let on = !v.iter().all(|p| e.tags.of(p) & (1 << n) != 0);
                e.tag(&v, n, on);
            }
            Do::Tidy(by) => {
                let mut v = self.items.clone();
                sort(&mut v, Order { by, down: matches!(by, By::Date | By::Size) });
                self.kept = v.iter().enumerate().map(|(n, i)| (desk::key(&i.path), self.room.nth(n))).collect();
                self.save();
                self.arrange();
            }
            Do::Say(c) => _ = call(c),
            Do::Terminal => util::terminal(&home),
            Do::All => self.pick((0..self.things.len()).collect(), Some(0)),
            Do::Wall => {
                if let [i] = &self.chosen()[..] {
                    set_wall(i, true);
                }
            }
            Do::NoFilm => no_film(),
        }
        Ok(())
    }

    // Menus.

    fn close_menu(&mut self, e: &Env) -> Result<()> {
        if let Some(m) = self.menu.take() {
            m.leave(e.motion.content_out())?;
            self.gone.push(m);
            self.s.timer(4, Some(260));
        }
        Ok(())
    }
    fn context(&mut self, e: &Env, at: (f32, f32)) -> Result<()> {
        let v: Vec<Item> = self.chosen().into_iter().cloned().collect();
        let mut m = vec![];
        if self.on_bin() {
            m.push(entry(g::OPEN, tr("Open"), "Enter", Do::Open));
            m.push(entry(g::DELETE, tr("Empty Recycle Bin…"), "", Do::EmptyBin));
        } else if v.is_empty() {
            m.push(entry('\u{E8F4}', tr("New folder"), "Ctrl+Shift+N", Do::NewFolder));
            m.push(sub(g::ADD, tr("New"), vec![]));
            m.push(entry(g::PASTE, tr("Paste"), "Ctrl+V", Do::Paste));
            if !self.undo.is_empty() {
                m.push(entry(g::UNDO, tr("Undo"), "Ctrl+Z", Do::Undo));
            }
            m.push(Entry::Line);
            m.push(tick(self.look.stacks, tr("Use stacks"), Do::Say(Call::Stacks)));
            if !self.look.stacks {
                m.push(sub(
                    '\u{E8CB}',
                    tr("Clean up by"),
                    [(By::Name, tr("Name")), (By::Kind, tr("Kind")), (By::Date, tr("Date modified")), (By::Size, tr("Size"))].map(|(b, n)| entry(' ', n, "", Do::Tidy(b))).into(),
                ));
            }
            let s = self.look.size;
            m.push(sub(
                '\u{E71E}',
                tr("Icon size"),
                vec![tick(s < 56, tr("Small"), Do::Say(Call::Small)), tick((56..76).contains(&s), tr("Normal"), Do::Say(Call::Normal)), tick(s >= 76, tr("Large"), Do::Say(Call::Large))],
            ));
            m.push(Entry::Line);
            m.push(entry(g::PICTURE, tr("Change wallpaper…"), "", Do::Say(Call::Wallpaper)));
            if self.film.is_some() {
                m.push(entry(g::CLOSE, tr("Stop the live wallpaper"), "", Do::NoFilm));
            }
            m.push(entry(g::SETTINGS, tr("Desktop settings…"), "", Do::Say(Call::Desk)));
            m.push(Entry::Line);
            m.push(entry('\u{E756}', tr("Open in Terminal"), "", Do::Terminal));
            m.push(sub(g::APPS, tr("From your apps"), vec![]));
        } else {
            m.push(entry(g::OPEN, tr("Open"), "Enter", Do::Open));
            if let [i] = &v[..] {
                if !i.folder() {
                    m.push(entry(g::APPS, tr("Open with…"), "", Do::OpenWith));
                    m.push(entry(g::FOLDER, tr("Show in Files"), "", Do::Reveal));
                }
                if matches!(i.kind, Kind::Image | Kind::Video) {
                    m.push(entry(g::PICTURE, tr("Use as wallpaper"), "", Do::Wall));
                }
            }
            m.push(entry('\u{E890}', tr("Quick Look"), tr("Space"), Do::Look));
            m.push(Entry::Line);
            m.push(entry(g::CUT, tr("Cut"), "Ctrl+X", Do::Cut));
            m.push(entry(g::COPY, tr("Copy"), "Ctrl+C", Do::Copy));
            if v.len() == 1 {
                m.push(entry(g::EDIT, tr("Rename"), "F2", Do::Rename));
            }
            m.push(entry(g::LINK, tr("Copy as path"), "", Do::CopyPath));
            m.push(Entry::Line);
            if v.iter().all(|i| i.kind == Kind::Archive) {
                m.push(entry('\u{E7B8}', tr("Unpack"), "", Do::Unpack));
            } else {
                m.push(entry('\u{F012}', tr("Compress"), "", Do::Pack));
            }
            m.push(Entry::Line);
            m.extend(TAGS.iter().enumerate().map(|(n, t)| Entry::Dot { color: rgb(t.1), on: v.iter().all(|i| e.tags.of(&i.path) & (1 << n) != 0), act: Do::Tag(n) }));
            m.push(Entry::Line);
            m.push(entry(g::INFO, tr("Properties"), "Alt+Enter", Do::Properties));
            m.push(sub(g::MORE, tr("From your apps"), vec![]));
            m.push(Entry::Line);
            m.push(entry(g::DELETE, tr("Move to Recycle Bin"), "Del", Do::Bin));
        }
        self.close_menu(e)?;
        let menu = Menu::open(e, &self.s, at, false, m)?;
        kit::above(&self.s.root, &menu.glass.root)?;
        self.menu = Some(menu);
        if self.on_bin() {
            return Ok(());
        }
        let (h, link, turn) = (self.h(), e.link.clone(), self.offers.as_ref().map_or(1, |o| o.0 + 1));
        let paths: Vec<String> = v.into_iter().map(|i| i.path).collect();
        let dir = self.dirs.first().cloned().filter(|_| paths.is_empty());
        let o = offers::ask(h, &paths, dir.as_deref(), move |o| {
            link.send(move |a| {
                if let Some((d, e)) = a.desk().filter(|(d, _)| d.offers.as_ref().is_some_and(|o| o.0 == turn)) {
                    let _ = d.offered(e, o);
                }
            });
        });
        self.offers = Some((turn, o));
        Ok(())
    }
    fn offered(&mut self, e: &Env, v: Vec<Offer>) -> Result<()> {
        let some = !self.picks.is_empty();
        let Some(m) = &mut self.menu else { return Ok(()) };
        kit::fill_offers(m, e, &self.s, v, Do::Offer, some.then_some(Do::More))
    }

    // What happens.

    pub fn event(&mut self, e: &mut Env, ev: Ev) -> Result<()> {
        match ev {
            Ev::Screen => {
                self.measure()?;
                self.arrange();
            }
            Ev::Shell => {
                // Explorer has started again, and with it its icons. They take a moment to come.
                self.s.timer(7, Some(1500));
            }
            Ev::Timer(7) => {
                self.s.timer(7, None);
                rancor_platform::desk::veil();
                rancor_platform::desk::lie_down(self.h());
            }
            Ev::Around => {
                // The news comes before the desktop of Windows has moved, so it is looked at again in a moment.
                rancor_platform::desk::lie_down(self.h());
                self.looks = 4;
                self.s.timer(9, Some(12));
                if self.film.is_some() {
                    self.s.timer(8, Some(350));
                }
            }
            Ev::Timer(9) => {
                rancor_platform::desk::lie_down(self.h());
                self.looks = self.looks.saturating_sub(1);
                self.s.timer(9, [None, Some(400), Some(120), Some(20)][self.looks.min(3) as usize]);
            }
            Ev::Timer(8) => self.watch_film(),
            Ev::Close => e.wishes.push(Wish::Bare),
            Ev::Size | Ev::Settings | Ev::Ask(..) => {}
            Ev::Active(on) => {
                if !on {
                    self.close_menu(e)?;
                    self.finish(e);
                }
            }
            Ev::Move(x, y) => {
                let p = self.s.point(x, y);
                self.moved(e, p)?;
            }
            Ev::Leave => {
                if let Some(m) = &mut self.menu {
                    m.hover(e, &self.s, None)?;
                }
            }
            Ev::Press(b, x, y, twice) => {
                let p = self.s.point(x, y);
                self.pressed(e, b, p, twice)?;
            }
            Ev::Release(b, x, y) => {
                let p = self.s.point(x, y);
                self.released(e, b, p)?;
            }
            Ev::Lost => {
                self.press = None;
                self.band.hide(Duration::from_millis(120))?;
            }
            Ev::Wheel(..) => self.close_menu(e)?,
            Ev::Key(k) => self.key(e, k)?,
            Ev::Char(c) => self.char(e, c),
            Ev::Timer(4) => {
                self.s.timer(4, None);
                for m in self.gone.drain(..) {
                    self.s.root.Children()?.Remove(&m.glass.root)?;
                }
            }
            Ev::Timer(5) => {
                self.s.timer(5, None);
                for l in self.leaving.drain(..) {
                    self.icons.Children()?.Remove(&l.visual)?;
                }
            }
            Ev::Timer(_) => {}
            Ev::Drag(at) => self.dragged(at.map(|p| self.s.point(p.0, p.1))),
            Ev::Drop(v, moves, x, y) => {
                let p = self.s.point(x, y);
                let on = self.target(p);
                self.dragged(None);
                let to = self.room.at(p.0, p.1);
                match on.and_then(|n| self.item(n)).cloned() {
                    Some(i) if i.path == BIN => self.work(e, Job::Bin(v), false),
                    Some(i) => {
                        let link = e.link.clone();
                        // It leaves the desktop, so there is nothing to choose afterwards.
                        folder::work(self.h(), if moves { Job::Move(v, i.path) } else { Job::Copy(v, i.path) }, move |d| {
                            link.send(move |a| {
                                if let Some((x, e)) = a.desk() {
                                    e.moved(&went(&d.undo));
                                    x.undo.extend(d.undo);
                                    x.ask(e);
                                }
                            });
                        });
                    }
                    None if moves && self.all_here(&v) => {
                        if let Some(g) = self.grip.take().filter(|_| !self.look.stacks) {
                            let from = self.room.at(g.0, g.1);
                            let which: Vec<usize> = (0..self.things.len()).filter(|n| self.item(*n).is_some_and(|i| v.iter().any(|p| same(p, &i.path)))).collect();
                            desk::carry(&mut self.at, &which, (to.0 as i32 - from.0 as i32, to.1 as i32 - from.1 as i32), &self.room);
                            for n in which {
                                self.kept.insert(self.keys[n].clone(), self.at[n]);
                            }
                            self.save();
                            self.dirty = true;
                        }
                    }
                    None => {
                        self.aim = Some(to);
                        if let Some(d) = self.dirs.first().cloned() {
                            self.work(e, if moves { Job::Move(v, d) } else { Job::Copy(v, d) }, false);
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn all_here(&self, v: &[String]) -> bool {
        v.iter().all(|p| self.items.iter().any(|i| same(&i.path, p)))
    }
    /// What would take the things that are over it: a folder or the bin.
    fn target(&self, (x, y): (f32, f32)) -> Option<usize> {
        let load = drag::load();
        self.under(x, y).filter(|n| self.item(*n).is_some_and(|i| (i.folder() || i.path == BIN) && !load.iter().any(|f| same(f, &i.path))))
    }
    fn dragged(&mut self, at: Option<(f32, f32)>) {
        let on = at.and_then(|p| self.target(p));
        if at.is_some() {
            let to = on.and_then(|n| self.item(n)).map(|i| i.path.clone()).or(self.dirs.first().cloned()).unwrap_or_default();
            drag::answer(!to.is_empty(), to == BIN || drag::moves(&to));
        }
        if on != self.drop_on {
            self.drop_on = on;
            self.dirty = true;
        }
    }
    fn moved(&mut self, e: &mut Env, (x, y): (f32, f32)) -> Result<()> {
        if let Some(m) = &mut self.menu {
            return m.hover(e, &self.s, Some((x, y)));
        }
        let over = self.edit.is_some() && self.text_at.0.contains(x, y);
        super::win::text_cursor(over);
        match &self.press {
            Some(Press::Thing(n, _)) if (x - self.from.0).hypot(y - self.from.1) > 5.0 => {
                let n = *n;
                self.press = None;
                capture(None);
                self.carry(e, n);
            }
            Some(Press::Band(from, was)) => {
                let r = rect(from.0.min(x), from.1.min(y), (x - from.0).abs(), (y - from.1).abs());
                let mut v = was.clone();
                for n in 0..self.things.len() {
                    let (pic, name) = self.rects(n);
                    let hit = |q: Rect| q.x < r.right() && r.x < q.right() && q.y < r.bottom() && r.y < q.bottom();
                    if hit(pic) || hit(name.inset(8.0, 6.0)) {
                        if was.contains(&n) {
                            v.remove(&n);
                        } else {
                            v.insert(n);
                        }
                    }
                }
                let lead = v.first().copied();
                self.pick(v, lead);
                let k = self.s.scale;
                self.band.go(r.scale(k), 4.0 * k, None, Duration::ZERO)?;
            }
            Some(Press::Text(r, size)) => {
                let (r, size) = (*r, *size);
                if let Some((_, t)) = &mut self.edit {
                    let shift = kit::shift(&e.gfx.shared, t, r.w, size);
                    t.place(e.gfx.shared.char_at(&t.text, size, 400, x - r.x + shift), true);
                    self.dirty = true;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn carry(&mut self, e: &mut Env, lead: usize) {
        let first = match self.things.get(lead) {
            Some(Thing::One(i)) => self.items[*i].clone(),
            Some(Thing::Pile(p, ..)) => match desk::top(&self.items, *p, 1).first() {
                Some(i) => self.items[*i].clone(),
                None => return,
            },
            None => return,
        };
        let mut items = vec![first.clone()];
        items.extend(self.chosen().into_iter().filter(|i| i.path != first.path && i.path != BIN).cloned());
        items.retain(|i| i.path != BIN);
        if items.is_empty() {
            return;
        }
        self.grip = Some(self.from);
        let px = (self.icon() * self.s.scale).round() as u32;
        let image = bundle(e, self.s.scale, &items, px);
        let paths: Vec<String> = items.into_iter().map(|i| i.path).collect();
        e.later(move || drag::carry(&paths, image));
    }
    fn pressed(&mut self, e: &mut Env, b: Button, (x, y): (f32, f32), twice: bool) -> Result<()> {
        self.from = (x, y);
        if let Some(m) = &self.menu {
            if m.covers(x, y) {
                return Ok(());
            }
            self.close_menu(e)?;
            if b != Button::Right {
                return Ok(());
            }
        }
        if b == Button::Left && self.edit.is_some() && self.text_at.0.inset(-6.0, -4.0).contains(x, y) {
            let (r, size) = self.text_at;
            if let Some((_, t)) = &mut self.edit {
                if twice {
                    t.select_all();
                } else {
                    let shift = kit::shift(&e.gfx.shared, t, r.w, size);
                    t.place(e.gfx.shared.char_at(&t.text, size, 400, x - r.x + shift), held(VK_SHIFT));
                    self.press = Some(Press::Text(r, size));
                    capture(Some(self.h()));
                }
            }
            self.dirty = true;
            return Ok(());
        }
        self.finish(e);
        let more = held(VK_CONTROL) || held(VK_SHIFT);
        match (self.under(x, y), b) {
            (Some(n), Button::Left) if twice && !more => {
                self.pick([n].into(), Some(n));
                // A stack has opened with the first click already.
                if !matches!(self.things[n], Thing::Pile(..)) {
                    self.open(e);
                }
            }
            (Some(n), Button::Left) => {
                let was = self.picks.contains(&n);
                if more {
                    let mut v = self.picks.clone();
                    if !v.remove(&n) {
                        v.insert(n);
                    }
                    self.pick(v, Some(n));
                } else if !was {
                    self.pick([n].into(), Some(n));
                } else {
                    self.lead = Some(n);
                }
                self.press = Some(Press::Thing(n, was && !more));
                capture(Some(self.h()));
            }
            (Some(n), Button::Right) => {
                if !self.picks.contains(&n) {
                    self.pick([n].into(), Some(n));
                }
                self.context(e, (x, y))?;
            }
            (None, Button::Left) => {
                let was = if more { self.picks.clone() } else { BTreeSet::new() };
                self.pick(was.clone(), None);
                self.press = Some(Press::Band((x, y), was));
                capture(Some(self.h()));
            }
            (None, Button::Right) => {
                self.pick(BTreeSet::new(), None);
                self.context(e, (x, y))?;
            }
            _ => {}
        }
        Ok(())
    }
    fn released(&mut self, e: &mut Env, b: Button, (x, y): (f32, f32)) -> Result<()> {
        if let Some(m) = &mut self.menu {
            let far = (x - self.from.0).hypot(y - self.from.1) > 6.0;
            let fresh = std::mem::take(&mut m.fresh);
            if let Some(a) = m.pick(x, y).filter(|_| !fresh || far) {
                self.close_menu(e)?;
                return self.act(e, a);
            }
            return Ok(());
        }
        let p = self.press.take();
        if p.is_some() && b == Button::Left {
            capture(None);
        }
        match p {
            Some(Press::Thing(n, was)) => match self.things.get(n).copied() {
                Some(Thing::Pile(p, ..)) if !held(VK_CONTROL) && !held(VK_SHIFT) => self.unfold(p),
                _ if was => self.pick([n].into(), Some(n)),
                _ => {}
            },
            Some(Press::Band(..)) => self.band.hide(Duration::from_millis(140))?,
            _ => {}
        }
        Ok(())
    }
    fn key(&mut self, e: &mut Env, k: u16) -> Result<()> {
        let (ctrl, shift, alt) = (held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU));
        let key = VIRTUAL_KEY(k);
        if let Some(m) = &mut self.menu {
            match m.key(e, &self.s, key)? {
                Did::Act(a) => {
                    self.close_menu(e)?;
                    self.act(e, a)?;
                }
                Did::Close => self.close_menu(e)?,
                Did::Nothing => {}
            }
            return Ok(());
        }
        let h = self.h();
        if let Some((_, t)) = &mut self.edit {
            match key {
                VK_ESCAPE => self.edit = None,
                VK_RETURN | VK_TAB => self.finish(e),
                _ => drop(kit::edit_key(t, k, h)),
            }
            self.dirty = true;
            return Ok(());
        }
        let step = match key {
            VK_LEFT => Some(Step::Left),
            VK_RIGHT => Some(Step::Right),
            VK_UP => Some(Step::Up),
            VK_DOWN if !ctrl => Some(Step::Down),
            VK_HOME => Some(Step::First),
            VK_END => Some(Step::Last),
            _ => None,
        };
        if let Some(s) = step {
            let was = self.picks.clone();
            self.step(s);
            if shift {
                let lead = self.lead;
                self.pick(self.picks.union(&was).copied().collect(), lead);
            }
            return Ok(());
        }
        let typing = self.typed.1.is_some_and(|t| t.elapsed() < Duration::from_millis(900));
        let a = match key {
            VK_RETURN if alt => Do::Properties,
            VK_RETURN | VK_DOWN => Do::Open,
            VK_SPACE if !typing => Do::Look,
            VK_F2 => Do::Rename,
            VK_DELETE if shift => Do::Erase,
            VK_DELETE => Do::Bin,
            VK_A if ctrl => Do::All,
            VK_C if ctrl && shift => Do::CopyPath,
            VK_C if ctrl => Do::Copy,
            VK_X if ctrl => Do::Cut,
            VK_V if ctrl => Do::Paste,
            VK_Z if ctrl => Do::Undo,
            VK_N if ctrl && shift => Do::NewFolder,
            VK_N if ctrl => {
                e.wishes.push(Wish::Window(self.dirs.first().cloned().unwrap_or_default()));
                return Ok(());
            }
            VK_F5 => {
                self.ask(e);
                return Ok(());
            }
            VK_ESCAPE => {
                if !self.cut.is_empty() {
                    self.cut.clear();
                    clipboard::clear(h);
                    self.dirty = true;
                }
                self.pick(BTreeSet::new(), None);
                return Ok(());
            }
            _ => return Ok(()),
        };
        self.act(e, a)
    }
    fn char(&mut self, _: &mut Env, c: char) {
        if c.is_control() || held(VK_CONTROL) != held(VK_MENU) || self.menu.is_some() {
            return;
        }
        if let Some((_, t)) = &mut self.edit {
            t.insert(&c.to_string());
            self.dirty = true;
            return;
        }
        let mut s = if self.typed.1.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) { self.typed.0.clone() } else { String::new() };
        if s.is_empty() && c == ' ' {
            return;
        }
        s.push(c);
        let v: Vec<Item> = (0..self.things.len())
            .map(|n| self.item(n).cloned().unwrap_or_else(|| Item { name: String::new(), path: String::new(), kind: Kind::Other, size: 0, modified: 0, added: 0, hidden: false, from: None }))
            .collect();
        if let Some(n) = typed(&v, 0, &s) {
            self.pick([n].into(), Some(n));
        }
        self.typed = (s, Some(Instant::now()));
    }

    // Painting.

    pub fn paint(&mut self, e: &mut Env) -> Result<()> {
        if self.tagged != e.tagged {
            self.tagged = e.tagged;
            self.dirty = true;
        }
        if !std::mem::take(&mut self.dirty) || !self.ready {
            return Ok(());
        }
        let k = self.s.scale;
        let size = self.icon();
        let cell = self.room.cell;
        let px = (size * k).round() as u32;
        let mut seen: HashSet<String> = HashSet::new();
        let fresh = self.cells.is_empty();
        for n in 0..self.things.len() {
            let t = self.things[n];
            let key = self.keys[n].clone();
            let (items, open): (Vec<Item>, bool) = match t {
                Thing::One(i) => (vec![self.items[i].clone()], false),
                Thing::Pile(p, _, open) => (desk::top(&self.items, p, 3).into_iter().map(|i| self.items[i].clone()).collect(), open),
            };
            let thumbs: Vec<Option<Rc<Bitmap>>> = items.iter().map(|i| e.thumb(i, px)).collect();
            let name = match t {
                Thing::One(i) => two_lines(&e.gfx.shared, self.items[i].shown(), cell.0 - 10.0, 500),
                Thing::Pile(p, n, _) => [two_lines(&e.gfx.shared, p.label(), cell.0 - 10.0, 500)[0].clone(), plural(n as u64, "item", "items", ["element", "elementy", "elementów"])],
            };
            let one = matches!(t, Thing::One(_));
            let face = Face {
                name,
                pics: items.iter().zip(&thumbs).map(|(i, t)| (i.kind, t.as_ref().map_or(0, |t| Rc::as_ptr(t) as usize), self.full && i.path == BIN)).collect(),
                tags: if one { e.tags.of(&items[0].path) } else { 0 },
                on: self.picks.contains(&n),
                cut: one && self.cut.contains(&items[0].path),
                named: one && self.edit.as_ref().is_some_and(|x| x.0 == items[0].path),
                open,
                drop: self.drop_on == Some(n),
                size,
                scale: k,
            };
            let to = self.room.of(self.at[n]);
            let new = !self.cells.contains_key(&key);
            if new {
                let layer = e.gfx.layer()?;
                kit::above(&self.icons, &layer.visual)?;
                self.cells.insert(key.clone(), Cell { layer, face: None, at: self.at[n] });
            }
            let c = self.cells.get_mut(&key).unwrap();
            if c.face.as_ref() != Some(&face) || c.layer.stale() {
                let pal = e.pal;
                c.layer.paint(cell.0, cell.1, k, |p| paint_cell(p, &pal, &items, &thumbs, &face, matches!(t, Thing::Pile(..))))?;
                c.face = Some(face);
            }
            let (x, y) = ((to.x * k).round(), (to.y * k).round());
            glide(&c.layer.visual, x, y, if new || c.at == self.at[n] { None } else { e.motion.follow() })?;
            c.at = self.at[n];
            if new && !fresh {
                c.layer.visual.SetCenterPoint(windows_numerics::Vector3 { X: cell.0 * k / 2.0, Y: (6.0 + size / 2.0) * k, Z: 0.0 })?;
                fade(&c.layer.visual, Some(0.0), 1.0, e.motion.content_in(), Duration::ZERO)?;
                scale(&c.layer.visual, Some(0.7), 1.0, e.motion.follow(), Duration::ZERO)?;
            }
            seen.insert(key);
        }
        let old: Vec<String> = self.cells.keys().filter(|k| !seen.contains(*k)).cloned().collect();
        for o in old {
            if let Some(c) = self.cells.remove(&o) {
                fade(&c.layer.visual, None, 0.0, Duration::from_millis(140), Duration::ZERO)?;
                self.leaving.push(c.layer);
                self.s.timer(5, Some(220));
            }
        }
        if fresh {
            fade(&self.icons, Some(0.0), 1.0, e.motion.content_in(), Duration::ZERO)?;
        }
        self.paint_field(e)
    }
    fn paint_field(&mut self, e: &Env) -> Result<()> {
        let at = self.edit.as_ref().and_then(|(p, _)| (0..self.things.len()).find(|n| self.item(*n).is_some_and(|i| i.path == *p)));
        let (Some(n), Some((_, t))) = (at, &self.edit) else {
            self.field.visual.SetIsVisible(false)?;
            self.caret.visual.SetIsVisible(false)?;
            self.text_at = Default::default();
            return Ok(());
        };
        let (c, k) = (e.pal, self.s.scale);
        let (pic, _) = self.rects(n);
        let w = (e.gfx.shared.measure(&t.text, TEXT, 400, None).0 + 22.0).clamp(80.0, 260.0);
        let r = rect((pic.cx() - w / 2.0).clamp(6.0, self.s.w - w - 6.0), pic.bottom() + 4.0, w, 22.0);
        let text = r.inset(7.0, 0.0);
        let mut caret = Rect::default();
        let room = 5.0;
        self.field.visual.SetOffset(windows_numerics::Vector3 { X: ((r.x - room) * k).round(), Y: ((r.y - room) * k).round(), Z: 0.0 })?;
        self.field.paint(r.w + 2.0 * room, r.h + 2.0 * room, k, |p| {
            p.inner(rect(room - r.x, room - r.y, self.s.w, self.s.hgt), |p| {
                p.fill(r.inset(-3.0, -3.0), 11.0, c.accent.alpha(0.45));
                p.fill(r, 8.0, if c.dark { rgb(0x2a2a2e) } else { Color::WHITE });
                p.stroke(r.inset(0.5, 0.5), 8.0, 1.0, c.accent);
                caret = kit::edit(p, &c, t, text, TEXT);
            })
        })?;
        self.field.visual.SetIsVisible(true)?;
        self.caret.visual.SetIsVisible(t.selection().0 == t.selection().1)?;
        self.caret.place(caret.scale(k))?;
        crate::win::caret(self.s.h, (caret.x * k) as i32, (caret.y * k) as i32, (caret.h * k) as i32);
        self.text_at = (text, TEXT);
        Ok(())
    }

    // The film.

    fn show_film(&mut self, e: &Env) -> Result<()> {
        if let Some(f) = self.film.take() {
            f.player.Pause()?;
            f.player.Close()?;
            self.ground.Children()?.RemoveAll()?;
            self.s.timer(8, None);
        }
        let path = self.look.live.clone();
        if path.is_empty() || !Path::new(&path).is_file() {
            return Ok(());
        }
        let c = &e.gfx.compositor;
        let player = MediaPlayer::new()?;
        player.CommandManager()?.SetIsEnabled(false)?;
        player.SetIsMuted(true)?;
        player.SetIsLoopingEnabled(true)?;
        player.SetAutoPlay(false)?;
        let surface = player.GetSurface(c)?;
        let b = c.CreateSurfaceBrushWithSurface(&surface.CompositionSurface()?)?;
        b.SetStretch(CompositionStretch::UniformToFill)?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetSize(windows_numerics::Vector2 { X: self.s.w * self.s.scale, Y: self.s.hgt * self.s.scale })?;
        visual.SetBrush(&b)?;
        // Until the first frame is there the wallpaper of Windows shows through.
        visual.SetOpacity(0.0)?;
        let link = e.link.clone();
        player.MediaOpened(&windows::Foundation::TypedEventHandler::new(move |_, _| {
            link.send(|a| {
                if let Some((d, _)) = a.desk() {
                    if let Some(f) = &d.film {
                        let _ = fade(&f.visual, Some(0.0), 1.0, Duration::from_millis(500), Duration::from_millis(120));
                    }
                }
            });
            Ok(())
        }))?;
        let uri = windows::Storage::StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_str()));
        let link = e.link.clone();
        let p = player.clone();
        // The file is looked up on another thread, as it may lie on a disk that sleeps.
        util::thread("film", move || {
            if let Ok(s) = uri.and_then(|u| u.join()).and_then(|f| MediaSource::CreateFromStorageFile(&f)) {
                let _ = p.SetSource(&s);
                link.send(|a| {
                    if let Some((d, _)) = a.desk() {
                        d.watch_film();
                    }
                });
            }
        });
        kit::above(&self.ground, &visual)?;
        self.film = Some(Film { player, _surface: surface, visual, on: false });
        self.s.timer(8, Some(350));
        Ok(())
    }
    /// Let it run only while somebody can see it, and on battery only if that is wanted.
    fn watch_film(&mut self) {
        let Some(f) = &mut self.film else { return };
        let on = (self.look.live_on_battery || rancor_platform::power::battery().is_none_or(|b| b.plugged)) && rancor_platform::desk::seen(self.s.h);
        if on != f.on {
            f.on = on;
            let _ = if on { f.player.Play() } else { f.player.Pause() };
        }
        // Maximising a window is told to nobody, so it is looked at now and then while there is a film.
        self.s.timer(8, Some(if on { 1000 } else { 2000 }));
    }
}

/// A picture or a film becomes the wallpaper.
pub fn set_wall(i: &Item, ours: bool) {
    if i.kind == Kind::Video {
        let _ = std::fs::write(util::data_dir().join("live.txt"), &i.path);
        call(Call::Live);
    } else {
        if ours {
            no_film();
        }
        let p = i.path.clone();
        util::thread("wallpaper", move || _ = rancor_platform::wallpaper::set(&p));
    }
}
fn no_film() {
    let _ = std::fs::write(util::data_dir().join("live.txt"), "");
    call(Call::Live);
}

/// Text on any picture: white, with a shadow all around it.
fn label(p: &Painter, t: &str, r: Rect, size: f32, k: f32) {
    for (dx, dy, a) in [(0.0, 1.0, 0.45), (0.0, 1.8, 0.18), (-1.0, 0.6, 0.16), (1.0, 0.6, 0.16), (0.0, -0.6, 0.12), (-1.6, 1.0, 0.07), (1.6, 1.0, 0.07)] {
        p.text(t, r.offset(dx, dy), style(size, 500, Color::BLACK.alpha(a), Align::Center));
    }
    p.text(t, r, style(size, 500, Color::WHITE.alpha(k), Align::Center));
}
fn paint_cell(p: &Painter, c: &rancor_core::color::Palette, items: &[Item], thumbs: &[Option<Rc<Bitmap>>], f: &Face, pile: bool) {
    let w = p.size.0;
    let s = f.size;
    let pic = rect((w - s) / 2.0, 6.0, s, s);
    if f.on || f.drop {
        let q = pic.inset(-5.0, -5.0);
        p.fill(q, 11.0, Color::BLACK.alpha(0.24));
        p.stroke(q.inset(0.75, 0.75), 10.5, 1.5, if f.drop { c.accent } else { Color::WHITE.alpha(0.42) });
    }
    let k = if f.cut { 0.5 } else { 1.0 };
    if pile && f.open {
        // The stack lies next to it now; here is how it closes.
        let r = pic.center(s * 0.72, s * 0.72);
        p.fill(r, r.w / 2.0, Color::BLACK.alpha(0.32));
        p.stroke(r.inset(0.5, 0.5), r.w / 2.0, 1.0, Color::WHITE.alpha(0.35));
        p.icon('\u{E70E}', r, s * 0.28, Color::WHITE);
    } else if pile {
        let part = s * 0.86;
        for (n, (i, t)) in items.iter().zip(thumbs).enumerate().rev() {
            let d = n as f32;
            let small = part * (1.0 - d * 0.09);
            let r = rect(pic.cx() - small / 2.0, pic.y + (s - part) - d * s * 0.1, small, small);
            draw_picture(p, i, t.as_deref(), r, 1.0 - d * 0.12, None);
        }
    } else if items[0].path == BIN {
        crate::views::mac::bin(p, pic, f.pics[0].2, true);
    } else {
        draw_picture(p, &items[0], thumbs[0].as_deref(), pic, k, None);
    }
    if f.named {
        return;
    }
    let mut y = pic.bottom() + 6.0;
    let lines = f.name.iter().filter(|l| !l.is_empty()).count();
    for (n, l) in f.name.iter().filter(|l| !l.is_empty()).enumerate() {
        let dim = pile && n == 1;
        let size = if dim { 11.0 } else { TEXT };
        let wide = p.measure(l, size, 500) + 1.0;
        let r = rect(w / 2.0 - wide / 2.0 - 6.0, y, wide + 12.0, 17.0);
        if n == 0 && f.tags != 0 {
            dots(p, c, f.tags, (r.x - 2.0).max(26.0), y + 9.0, true, None);
        }
        if (f.on || f.drop) && !dim {
            p.fill(rect(r.x, r.y, r.w, if n + 1 < lines && !pile { 18.0 } else { 17.0 }), 5.0, chosen_ink(c.accent));
            p.text(l, r, style(size, 500, Color::WHITE, Align::Center));
        } else {
            label(p, l, r, size, if dim { 0.8 } else { k });
        }
        y += 17.0;
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        if let Some(f) = &self.film {
            let _ = f.player.Close();
        }
        rancor_platform::desk::restore();
    }
}
