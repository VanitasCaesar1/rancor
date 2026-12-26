//! The window that shows folders.
use super::kit::size as bytes;
use super::kit::{self, capsule, entry, glyph, spot, style, sub, tick, Did, Entry, Lights, Menu, Pane, Spot};
use super::scroll::Scroll;
use super::win::{self, Button, Ev, Stage};
use super::{art, drag, Env, Wish};
use crate::ui::g;
use crate::win::{capture, held};
pub use asking::begin;
use asking::Asking;
use columns::{Col, Which};
use rancor_compose::glass::{fade, go};
use rancor_compose::parts::{behind, Caret, Frame, Frost};
use rancor_compose::{Align, Layer, Painter};
use rancor_core::ask::Ask;
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::edit::TextBox;
use rancor_core::i18n::{plural, tr};
use rancor_core::listing::{self, allowed, crumbs, extension, free_name, typed, when, By, Grid, Item, Kind, Order, Picks, Step};
use rancor_core::tags::TAGS;
use rancor_core::{rect, Rect};
use rancor_platform::folder::{self, Done, Job, Known, Watch};
use rancor_platform::offers::{self, Offer, Offers};
use rancor_platform::{apps, clipboard, stats, util};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE};
use windows::UI::Composition::*;
use windows_numerics::Vector3;

#[path = "asking.rs"]
mod asking;
#[path = "columns.rs"]
mod columns;

const SIDE: f32 = 216.0;
const TOP: f32 = 54.0;
const HEAD: f32 = 28.0;
const FOOT: f32 = 30.0;
/// The row of tabs, when there is more than one.
const TABS: f32 = 34.0;
const ROW: f32 = 28.0;
const ICONS: [f32; 5] = [40.0, 56.0, 76.0, 104.0, 144.0];
const TEXT: f32 = 12.5;

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Dir(String),
    Recents,
    Bin,
    /// Everything with this mark.
    Tag(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Icons,
    List,
    /// Folders next to each other.
    Columns,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Shut,
    Small,
    Big,
    Go(Place),
    Back,
    Next,
    Up,
    View(View),
    Sort(By),
    SortMenu,
    MoreMenu,
    Search,
    NoSearch,
    NewFolder,
    Hidden,
    Zoom(i32),
    Open,
    OpenNew,
    Look,
    Copy,
    Cut,
    Paste,
    CopyPath,
    Rename,
    Pack,
    Unpack,
    Bin,
    Erase,
    Restore,
    Empty,
    Undo,
    Properties,
    OpenWith,
    More,
    /// Something another program offers.
    Offer(u32),
    /// As the picture of the desktop.
    Wall,
    All,
    Tab(usize),
    ShutTab(usize),
    NewTab,
    OpenTab,
    /// Put this mark on what is chosen, or take it off.
    Tag(usize),
    Pin(String),
    Unpin(String),
    Terminal,
    /// While a program asks for a file: give it what is chosen, or nothing.
    Take,
    Leave,
    Name,
    Types,
    Type(usize),
    /// Let Windows ask instead, this time.
    Theirs,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Search,
    /// The path of what gets another name.
    Rename(String),
    /// Where to go, typed.
    Path,
    /// What a program is to save something as.
    Name,
}
struct Edit {
    what: What,
    text: TextBox,
}

/// What the button was pressed on.
#[derive(Clone, Debug, PartialEq)]
enum Press {
    Spot(Do, Rect),
    /// Something chosen already: the rest is let go only when this turns out to be no drag.
    Item(usize, bool),
    /// A rubber band from here, over what was chosen before.
    Band((f32, f32), Picks),
    Bar(f32, f32),
    Text(Rect, f32),
    /// A tab on its way to another place in the row.
    Tab,
    /// The line between two columns: how many are left of it.
    Width(usize),
}

/// One folder of several in the same window, while another one is shown.
#[derive(Clone, Debug)]
struct Tab {
    place: Place,
    back: Vec<(Place, f32)>,
    next: Vec<(Place, f32)>,
    y: f32,
}

/// What is remembered from one time to the next.
struct Keep {
    view: View,
    order: Order,
    hidden: bool,
    zoom: usize,
    pins: Vec<String>,
    size: (f32, f32),
    /// How wide a column is.
    col: f32,
    /// Whether this is about the window that comes when a program asks.
    ask: bool,
}
impl Keep {
    fn file(ask: bool) -> std::path::PathBuf {
        util::data_dir().join(if ask { "ask.json" } else { "files.json" })
    }
    fn load(ask: bool) -> Keep {
        let v: serde_json::Value = std::fs::read(Self::file(ask)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let n = |k: &str, d: f64| v[k].as_f64().unwrap_or(d);
        Keep {
            view: match v["view"].as_u64() {
                Some(2) if !ask => View::Columns,
                _ if v["list"] == true => View::List,
                _ => View::Icons,
            },
            col: n("col", 236.0).clamp(150.0, 480.0) as f32,
            order: Order { by: [By::Name, By::Date, By::Size, By::Kind][n("by", 0.0) as usize % 4], down: v["down"] == true },
            hidden: v["hidden"] == true,
            zoom: (n("zoom", 2.0) as usize).min(ICONS.len() - 1),
            pins: v["pins"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect(),
            size: (n("w", if ask { 900.0 } else { 1060.0 }).clamp(520.0, 4000.0) as f32, n("h", if ask { 580.0 } else { 680.0 }).clamp(420.0, 3000.0) as f32),
            ask,
        }
    }
    fn save(&self) {
        let v = serde_json::json!({
            "list": self.view == View::List, "view": self.view as u8, "col": self.col, "by": self.order.by as u8, "down": self.order.down, "hidden": self.hidden,
            "zoom": self.zoom, "pins": self.pins, "w": self.size.0, "h": self.size.1,
        });
        let _ = std::fs::create_dir_all(util::data_dir());
        let _ = std::fs::write(Self::file(self.ask), v.to_string());
    }
}

/// A row of the sidebar.
struct Side {
    r: Rect,
    glyph: char,
    /// A dot of this colour instead of the glyph.
    dot: Option<Color>,
    label: String,
    place: Option<Place>,
}

pub struct Browser {
    s: Stage,
    keep: Keep,
    dark: bool,
    base: ContainerVisual,
    /// Everything about the content that comes and goes with a folder.
    page: ContainerVisual,
    leaving: Vec<(ContainerVisual, Instant)>,
    scroll: Scroll,
    frost: [Frost; 2],
    side: Pane<Do>,
    top: Pane<Do>,
    foot: Pane<Do>,
    lights: Lights,
    /// With columns: those left of the one with the keyboard, the one right of it, and the lines between.
    cols: Vec<Col>,
    next_col: Option<Col>,
    lines: Vec<Frame>,
    /// How far they are moved to the left.
    off: f32,
    info: Pane<Do>,
    info_of: Option<Item>,
    here: Frame,
    hover: Frame,
    pointed: Frame,
    band: Frame,
    field: Layer,
    caret: Caret,
    menu: Option<Menu<Do>>,
    offers: Option<(u64, Offers)>,
    gone: Vec<Menu<Do>>,

    places: Vec<(char, String, Place)>,
    disks: Vec<stats::Disk>,
    rows: Vec<Side>,

    /// All tabs; what is said here about the one that is shown is out of date.
    tabs: Vec<Tab>,
    tab: usize,
    /// The state of the marks that was painted.
    tagged: u32,
    place: Place,
    back: Vec<(Place, f32)>,
    next: Vec<(Place, f32)>,
    /// Everything there is, and what is shown of it, in order.
    all: Vec<Item>,
    items: Vec<Item>,
    found: Vec<Item>,
    grid: Grid,
    picks: Picks,
    names: HashMap<String, [String; 2]>,
    /// Chosen as soon as it turns up; the first is given a name at once when the flag is set.
    want: Option<(Vec<String>, bool)>,
    /// Something new was asked of another program: since when, and what was there before.
    news: Option<(Instant, std::collections::HashSet<String>)>,
    wait: bool,
    failed: bool,
    free: Option<u64>,
    turn: u64,
    _watch: Option<Watch>,
    undo: Vec<Job>,
    cut: Vec<String>,

    /// A program waits for an answer.
    ask: Option<Asking>,
    edit: Option<Edit>,
    /// What is being renamed, as it is painted.
    named: Option<String>,
    /// Where the text of the field is, and its size.
    text_at: (Rect, f32),
    press: Option<Press>,
    from: (f32, f32),
    pointer: Option<(f32, f32)>,
    typed: (String, Option<Instant>),
    drop_on: Option<(String, Option<Rect>)>,
    active: bool,
    over_lights: bool,
    dirty: Dirty,
}
#[derive(Clone, Copy, Default)]
struct Dirty {
    size: bool,
    side: bool,
    bars: bool,
    field: bool,
    /// What is right of the column with the keyboard.
    next: bool,
    info: bool,
}
impl Dirty {
    const ALL: Dirty = Dirty { size: true, side: true, bars: true, field: true, next: true, info: true };
}

pub fn same(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\').eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

impl Browser {
    pub fn new(e: &mut Env, path: &str, ask: Option<Ask>) -> Result<Browser> {
        let mut keep = Keep::load(ask.is_some());
        if ask.is_some() {
            // What stands in the sidebar is the same everywhere.
            keep.pins = Keep::load(false).pins;
        }
        let s = Stage::new(&e.gfx, ask.as_ref().map_or(tr("Files"), |a| &a.title), keep.size, ask.as_ref().map(|a| a.window))?;
        if ask.is_some() {
            s.aside();
        }
        let c = &e.gfx.compositor;
        let known = [
            (g::HOME, tr("Home"), Known::Home),
            (g::SCREEN, tr("Desktop"), Known::Desktop),
            (g::FILE, tr("Documents"), Known::Documents),
            ('\u{E896}', tr("Downloads"), Known::Downloads),
            (g::PICTURE, tr("Pictures"), Known::Pictures),
            ('\u{E8D6}', tr("Music"), Known::Music),
            ('\u{E714}', tr("Videos"), Known::Videos),
        ];
        let mut places = vec![(g::CLOCK, tr("Recents").to_string(), Place::Recents)];
        places.extend(known.into_iter().filter_map(|(gl, n, k)| Some((gl, n.to_string(), Place::Dir(folder::known(k)?)))));
        let page = c.CreateContainerVisual()?;
        let scroll = Scroll::new(&e.gfx, e.pal.dark)?;
        let mut b = Browser {
            base: c.CreateContainerVisual()?,
            frost: Self::frosts(e, s.scale)?,
            side: Pane::new(e)?,
            top: Pane::new(e)?,
            foot: Pane::new(e)?,
            lights: Lights::new(e)?,
            cols: vec![],
            next_col: None,
            lines: (0..16).map(|_| Frame::new(&e.gfx, (1.0, 1.0), 0.0, Color::WHITE)).collect::<Result<_>>()?,
            off: 0.0,
            info: Pane::new(e)?,
            info_of: None,
            here: Frame::new(&e.gfx, (1.0, 1.0), 0.0, Color::WHITE)?,
            hover: Frame::new(&e.gfx, (1.0, 1.0), 0.0, Color::WHITE)?,
            pointed: Frame::new(&e.gfx, (1.0, 1.0), 0.0, Color::WHITE)?,
            band: Frame::new(&e.gfx, (1.0, 1.0), 0.0, Color::WHITE)?,
            field: e.gfx.layer()?,
            caret: Caret::new(&e.gfx, e.pal.accent)?,
            menu: None,
            offers: None,
            gone: vec![],
            dark: e.pal.dark,
            s,
            keep,
            page,
            leaving: vec![],
            scroll,
            places,
            disks: vec![],
            rows: vec![],
            tabs: vec![Tab { place: Place::Recents, back: vec![], next: vec![], y: 0.0 }],
            tab: 0,
            tagged: e.tagged,
            place: Place::Recents,
            back: vec![],
            next: vec![],
            all: vec![],
            items: vec![],
            found: vec![],
            grid: Grid::list(100.0, 0, ROW),
            picks: Picks::default(),
            names: HashMap::new(),
            want: None,
            news: None,
            wait: false,
            failed: false,
            free: None,
            turn: 0,
            _watch: None,
            undo: vec![],
            cut: vec![],
            ask: ask.map(Asking::new),
            edit: None,
            named: None,
            text_at: Default::default(),
            press: None,
            from: (0.0, 0.0),
            pointer: None,
            typed: (String::new(), None),
            drop_on: None,
            active: true,
            over_lights: false,
            dirty: Dirty::ALL,
        };
        b.dress(e)?;
        b.s.icon();
        drag::accept(b.h());
        let h = b.h();
        let link = e.link.clone();
        util::thread("disks", move || {
            let d = stats::disks();
            link.send(move |a| {
                if let Some((b, _)) = a.browser(h) {
                    b.disks = d;
                    b.dirty.side = true;
                }
            });
        });
        let first = Path::new(path);
        let (dir, pick) = match () {
            _ if path == "bin" => (Place::Bin, None),
            _ if path == "recents" => (Place::Recents, None),
            _ if first.is_dir() => (Place::Dir(path.into()), None),
            _ if first.is_file() => (Place::Dir(first.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()), Some(path.to_string())),
            _ => (Place::Dir(folder::known(Known::Home).unwrap_or(r"C:\".into())), None),
        };
        b.want = pick.map(|p| (vec![p], false));
        b.load(e, dir)?;
        b.asked_at_last(e);
        b.fill_cols(e)?;
        b.paint(e)?;
        b.s.show();
        Ok(b)
    }
    /// Is this the window for that? One without a place of its own is any window.
    pub fn shows(&self, path: &str) -> bool {
        match &self.place {
            _ if self.ask.is_some() => false,
            Place::Dir(d) => path.is_empty() || same(d, path),
            Place::Bin => path == "bin",
            Place::Recents => path == "recents",
            Place::Tag(_) => false,
        }
    }
    pub fn front(&self) {
        self.s.show();
    }
    pub fn h(&self) -> isize {
        self.s.h
    }
    fn plate(c: &Palette) -> Color {
        if c.dark {
            rgb(0x1b1b1e).alpha(0.86)
        } else {
            rgb(0xfdfdfe).alpha(0.96)
        }
    }
    fn frosts(e: &Env, k: f32) -> Result<[Frost; 2]> {
        let t = if e.pal.dark { rgb(0x1f1f22).alpha(0.62) } else { rgb(0xfafafc).alpha(0.70) };
        Ok([Frost::new(&e.gfx, 16.0 * k, t, e.clear)?, Frost::new(&e.gfx, 16.0 * k, t, e.clear)?])
    }
    /// Put the parts on top of each other, in the colours of now.
    fn dress(&mut self, e: &Env) -> Result<()> {
        let c = &e.pal;
        self.dark = c.dark;
        self.s.dark(c.dark);
        let root = &self.s.root.clone();
        root.Children()?.RemoveAll()?;
        self.base = behind(&e.gfx, Self::plate(c), e.clear)?;
        self.frost = Self::frosts(e, self.s.scale)?;
        let light = |a: f32| if c.dark { Color::WHITE.alpha(a) } else { Color::BLACK.alpha(a * 0.8) };
        self.here.color(&e.gfx, light(0.12))?;
        self.hover.color(&e.gfx, light(0.075))?;
        self.pointed.color(&e.gfx, light(0.05))?;
        self.band.color(&e.gfx, light(0.13))?;
        for l in &self.lines {
            l.color(&e.gfx, light(0.11))?;
        }
        self.caret = Caret::new(&e.gfx, c.accent)?;
        kit::above(root, &self.base)?;
        self.leaving.clear();
        self.page = e.gfx.compositor.CreateContainerVisual()?;
        kit::above(root, &self.page)?;
        self.clear_cols();
        self.fresh_page(e)?;
        self.fill_cols(e)?;
        kit::above(root, &self.frost[0].visual)?;
        kit::above(root, &self.frost[1].visual)?;
        kit::above(root, &self.top.layer.visual)?;
        kit::above(root, &self.foot.layer.visual)?;
        kit::above(root, &self.here.visual)?;
        kit::above(root, &self.side.layer.visual)?;
        kit::above(root, &self.hover.visual)?;
        kit::above(root, &self.lights.layer.visual)?;
        kit::above(root, &self.field.visual)?;
        kit::above(root, &self.caret.visual)?;
        self.menu = None;
        self.gone.clear();
        self.dirty = Dirty::ALL;
        Ok(())
    }
    pub fn restyle(&mut self, e: &Env) {
        let _ = self.dress(e);
    }
    /// A new scroller for what comes; the old one is on its way out.
    fn fresh_page(&mut self, e: &Env) -> Result<()> {
        let mut s = Scroll::new(&e.gfx, e.pal.dark)?;
        s.place(self.view_rect(), self.pads(), 0.0, self.s.scale)?;
        self.scroll = s;
        self.page.Children()?.RemoveAll()?;
        // Columns that are pushed out on the left do not show below the sidebar.
        let clip = e.gfx.compositor.CreateInsetClip()?;
        if self.in_columns() {
            clip.SetLeftInset((SIDE * self.s.scale).round() - 1.0)?;
        }
        let all = windows_numerics::Vector2 { X: self.s.w * self.s.scale, Y: self.s.hgt * self.s.scale };
        self.page.SetSize(all)?;
        self.page.SetClip(&clip)?;
        kit::above(&self.page, &self.pointed.visual)?;
        kit::above(&self.page, &self.scroll.root)?;
        kit::above(&self.page, &self.info.layer.visual)?;
        for l in &self.lines {
            kit::above(&self.page, &l.visual)?;
        }
        kit::above(&self.page, &self.band.visual)?;
        kit::above(&self.page, self.scroll.bar())
    }

    // Where things are.

    /// Everything right of the sidebar.
    fn area(&self) -> Rect {
        rect(SIDE, 0.0, (self.s.w - SIDE).max(1.0), self.s.hgt.max(1.0))
    }
    fn view_rect(&self) -> Rect {
        if self.in_columns() {
            return self.main_col();
        }
        self.area()
    }
    fn pads(&self) -> (f32, f32) {
        (self.head() + if self.keep.view == View::List { HEAD } else { 0.0 }, self.low())
    }
    /// Where the row of buttons, and of tabs, ends.
    fn head(&self) -> f32 {
        TOP + if self.tabs.len() > 1 { TABS } else { 0.0 }
    }
    fn make_grid(&self) -> Grid {
        let (w, n) = (self.view_rect().w, self.items.len());
        match self.keep.view {
            View::Icons => {
                let i = ICONS[self.keep.zoom];
                Grid::icons(w, n, ((i + 40.0).max(96.0), i + 56.0))
            }
            View::List | View::Columns => Grid::list(w, n, ROW),
        }
    }
    fn lay_out(&mut self) -> Result<()> {
        self.grid = self.make_grid();
        if self.in_columns() {
            return self.lay_cols(None);
        }
        self.scroll.place(self.view_rect(), self.pads(), self.grid.height(), self.s.scale)
    }
    fn px(&self, r: Rect) -> Rect {
        let k = self.s.scale;
        rect((r.x * k).round(), (r.y * k).round(), (r.w * k).round(), (r.h * k).round())
    }

    // What is in the folder.

    fn load(&mut self, e: &mut Env, p: Place) -> Result<()> {
        self.turn += 1;
        self.place = p;
        self.wait = true;
        self.failed = false;
        self.free = None;
        self.close_edit();
        self.found.clear();
        self.names.clear();
        self.picks = Picks::default();
        e.forget();
        if self.ask.is_none() {
            self.s.title(&self.title());
        }
        self.watch_here(e);
        self.dirty = Dirty::ALL;
        self.ask(e);
        Ok(())
    }
    fn watch_here(&mut self, e: &Env) {
        self._watch = match &self.place {
            Place::Dir(d) => {
                let (h, t, link) = (self.h(), self.turn, e.link.clone());
                folder::watch(d, move || {
                    link.send(move |a| {
                        if let Some((b, e)) = a.browser(h).filter(|(b, _)| b.turn == t) {
                            b.ask(e);
                        }
                    });
                })
            }
            _ => None,
        };
    }
    /// Read the folder on a thread. A folder that answers fast is shown at once, without a moment of nothing.
    fn ask(&mut self, e: &Env) {
        let (h, t, link, place) = (self.h(), self.turn, e.link.clone(), self.place.clone());
        let marked = if let Place::Tag(n) = &place { e.tags.with(*n) } else { vec![] };
        util::thread("list", move || {
            let r = match &place {
                Place::Dir(d) => folder::list(d),
                Place::Bin => folder::bin(),
                Place::Recents => Ok(apps::recent(80).into_iter().filter_map(|(_, p)| folder::one(&p)).collect()),
                Place::Tag(_) => Ok(marked.iter().filter_map(|p| folder::one(p)).collect()),
            };
            let free = match &place {
                Place::Dir(d) => folder::free(d),
                _ => None,
            };
            link.send(move |a| {
                if let Some((b, e)) = a.browser(h).filter(|(b, _)| b.turn == t) {
                    b.failed = r.is_err();
                    b.free = free;
                    let first = std::mem::take(&mut b.wait);
                    b.all = r.unwrap_or_default();
                    if let Some(p) = b.news.as_ref().and_then(|n| came(n, &b.all)) {
                        b.want = Some((vec![p], true));
                        b.news = None;
                    }
                    // Something with a mark is not here any more: who knows where it went?
                    if let Some(d) = b.dir().filter(|_| !b.failed) {
                        let here = |p: &str| Path::new(p).parent().is_some_and(|x| same(&x.to_string_lossy(), d));
                        if e.tags.all().iter().any(|(p, _)| here(p) && !b.all.iter().any(|i| same(&i.path, p))) {
                            e.mend();
                        }
                    }
                    b.arrange(e);
                    if first {
                        let _ = b.arrive(e);
                    }
                }
            });
        });
    }
    /// Choose and sort what is shown, and keep what was chosen by the user.
    fn arrange(&mut self, e: &mut Env) {
        let chosen: Vec<String> = self.picks.set.iter().filter_map(|i| self.items.get(*i)).map(|i| i.path.clone()).collect();
        let q = match &self.edit {
            Some(Edit { what: What::Search, text }) => text.text.trim().to_lowercase(),
            _ => String::new(),
        };
        let fits = |i: &&Item| {
            (self.keep.hidden || !i.hidden)
                && self.ask.as_ref().is_none_or(|q| q.a.shows(&i.name, i.folder() || i.kind == Kind::Link))
                && q.split_whitespace().all(|w| i.name.to_lowercase().contains(w))
        };
        let mut v: Vec<Item> = self.all.iter().filter(fits).cloned().collect();
        if self.place != Place::Recents || self.keep.order.by != By::Name {
            listing::sort(&mut v, self.keep.order);
        }
        if !q.is_empty() {
            v.extend(self.found.iter().filter(|f| fits(f) || self.ask.is_none()).filter(|f| !self.all.iter().any(|i| same(&i.path, &f.path))).cloned());
        }
        self.items = v;
        // All of a big folder may be chosen, so they are not compared one by one.
        let key = |p: &str| p.trim_end_matches('\\').to_ascii_lowercase();
        let find = |ps: &[String]| {
            let ps: std::collections::HashSet<String> = ps.iter().map(|p| key(p)).collect();
            let some = !ps.is_empty();
            Picks::many(self.items.iter().enumerate().filter(|(_, i)| some && ps.contains(&key(&i.path))).map(|x| x.0))
        };
        let wanted = self.want.as_ref().map(|w| find(&w.0)).filter(|p| !p.set.is_empty());
        let want = wanted.is_some().then(|| self.want.take()).flatten();
        self.picks = wanted.unwrap_or_else(|| find(&chosen));
        self.dirty.bars = true;
        self.dirty.next = true;
        let _ = self.lay_out();
        self.scroll.spoil();
        if let Some((_, name)) = want {
            self.reveal(e);
            if name {
                self.rename();
            }
        }
        if let Some(Edit { what: What::Rename(p), .. }) = &self.edit {
            if !self.items.iter().any(|i| same(&i.path, p)) {
                self.edit = None;
            }
            self.dirty.field = true;
        }
        self.look_under();
    }
    /// The new folder comes in while the old one goes.
    fn arrive(&mut self, e: &Env) -> Result<()> {
        let t = e.motion.content_in();
        fade(&self.page, Some(0.0), 1.0, t, Duration::ZERO)
    }
    fn travel(&mut self, e: &mut Env, to: Place, deeper: bool, y: f32) -> Result<()> {
        if to == self.place {
            return Ok(());
        }
        self.turn_to(e, to, if deeper { 1.0 } else { -1.0 }, y)
    }
    /// Show another place. `way`: from which side it comes.
    fn turn_to(&mut self, e: &mut Env, to: Place, way: f32, y: f32) -> Result<()> {
        self.close_edit();
        // What is there moves aside and fades; what comes follows from the other side.
        self.next_col.iter_mut().for_each(|c| c.scroll.hide_bar().unwrap_or_default());
        let old = std::mem::replace(&mut self.page, e.gfx.compositor.CreateContainerVisual()?);
        self.s.root.Children()?.InsertAbove(&self.page, &old)?;
        let t = e.motion.content_in();
        let way = way * 26.0 * self.s.scale;
        for v in [&self.pointed.visual, &self.band.visual].into_iter().chain(self.lines.iter().map(|l| &l.visual)) {
            old.Children()?.Remove(v)?;
        }
        old.Children()?.Remove(&self.info.layer.visual)?;
        fade(&old, None, 0.0, e.motion.content_out(), Duration::ZERO)?;
        go(&old, h!("Offset.X"), None, -way, e.motion.retreat(), Duration::ZERO)?;
        self.leaving.push((old, Instant::now() + t));
        self.s.timer(4, Some(260));
        self.pointed.hide(Duration::ZERO)?;
        self.page.SetOpacity(0.0)?;
        go(&self.page, h!("Offset.X"), Some(way), 0.0, e.motion.retreat(), Duration::ZERO)?;
        self.fresh_page(e)?;
        self.items.clear();
        self.all.clear();
        self.clear_cols();
        self.load(e, to)?;
        self.fill_cols(e)?;
        self.lay_out()?;
        if y > 0.0 {
            // Back to where it was left, as soon as it is there again.
            self.scroll.total = y + self.s.hgt;
            self.scroll.place(self.view_rect(), self.pads(), y + self.s.hgt * 2.0, self.s.scale)?;
            self.scroll.to(y, None)?;
        }
        Ok(())
    }
    fn go(&mut self, e: &mut Env, to: Place) -> Result<()> {
        if to == self.place {
            return Ok(());
        }
        let deeper = match (&self.place, &to) {
            (Place::Dir(a), Place::Dir(b)) => !a.to_lowercase().starts_with(&b.to_lowercase()),
            _ => true,
        };
        self.back.push((self.place.clone(), self.scroll.goal()));
        self.next.clear();
        if let Some(w) = self.dir_of(&to).and_then(|d| self.col_with(d)) {
            return self.become_col(e, w);
        }
        self.travel(e, to, deeper, 0.0)
    }
    // Several folders in one window.

    fn now(&self) -> Tab {
        Tab { place: self.place.clone(), back: self.back.clone(), next: self.next.clone(), y: self.scroll.goal() }
    }
    fn show_tab(&mut self, e: &mut Env, i: usize) -> Result<()> {
        if i == self.tab || i >= self.tabs.len() {
            return Ok(());
        }
        self.tabs[self.tab] = self.now();
        self.switch(e, i)
    }
    fn switch(&mut self, e: &mut Env, i: usize) -> Result<()> {
        self.tab = i;
        let t = self.tabs[i].clone();
        (self.back, self.next) = (t.back, t.next);
        self.turn_to(e, t.place, 0.0, t.y)
    }
    /// One more, next to this one.
    fn add_tab(&mut self, e: &mut Env, p: Place) -> Result<()> {
        let one = self.tabs.len() == 1;
        self.tabs[self.tab] = self.now();
        self.tabs.insert(self.tab + 1, Tab { place: p, back: vec![], next: vec![], y: 0.0 });
        self.dirty.size |= one;
        self.switch(e, self.tab + 1)
    }
    fn shut_tab(&mut self, e: &mut Env, i: usize) -> Result<()> {
        if self.tabs.len() < 2 {
            self.leave(e);
            return Ok(());
        }
        self.tabs.remove(i);
        self.dirty.size |= self.tabs.len() == 1;
        self.dirty.bars = true;
        if i == self.tab {
            self.switch(e, i.min(self.tabs.len() - 1))
        } else {
            self.tab -= (i < self.tab) as usize;
            self.lay_out()
        }
    }
    /// Where the tab with this number is.
    fn tab_place(&self, i: usize) -> Rect {
        let v = self.area();
        let w = ((v.w - 24.0 - 34.0) / self.tabs.len() as f32).min(260.0);
        rect(v.x + 12.0 + i as f32 * w, TOP - 1.0, w - 4.0, TABS - 6.0)
    }

    fn title(&self) -> String {
        self.name_of(&self.place)
    }
    fn name_of(&self, p: &Place) -> String {
        match p {
            Place::Recents => tr("Recents").into(),
            Place::Bin => tr("Recycle Bin").into(),
            Place::Tag(n) => tr(TAGS[*n].0).into(),
            Place::Dir(d) => {
                let known = self.places.iter().find(|p| matches!(&p.2, Place::Dir(x) if same(x, d)));
                known.map(|p| p.1.clone()).or_else(|| crumbs(d).pop().map(|c| c.0)).unwrap_or_default()
            }
        }
    }
    fn dir_of<'a>(&self, p: &'a Place) -> Option<&'a str> {
        match p {
            Place::Dir(d) => Some(d),
            _ => None,
        }
    }
    fn dir(&self) -> Option<&str> {
        match &self.place {
            Place::Dir(d) => Some(d),
            _ => None,
        }
    }
    fn chosen(&self) -> Vec<&Item> {
        self.picks.set.iter().filter_map(|i| self.items.get(*i)).collect()
    }
    fn paths(&self) -> Vec<String> {
        self.chosen().into_iter().map(|i| i.path.clone()).collect()
    }
    pub fn pictured(&mut self, path: &str) {
        if let Some(i) = self.items.iter().position(|i| i.path == path) {
            self.spoil(i);
        }
        if self.in_columns() {
            self.cols.iter_mut().chain(&mut self.next_col).filter(|c| c.items.iter().any(|i| i.path == path)).for_each(|c| c.scroll.spoil());
            self.dirty.info |= self.info_of.as_ref().is_some_and(|i| i.path == path);
        }
    }
    fn spoil(&mut self, i: usize) {
        let r = self.grid.of(i);
        self.scroll.spoil_part(r.y, r.bottom());
    }
    /// Choose something else, and paint only what that changes.
    fn pick(&mut self, e: &mut Env, p: Picks) {
        let p = self.allowed_picks(p);
        let changed: Vec<usize> = self.picks.set.symmetric_difference(&p.set).copied().collect();
        if changed.len() > 400 {
            self.scroll.spoil();
        } else {
            changed.into_iter().for_each(|i| self.spoil(i));
        }
        self.dirty.bars |= self.picks.set.len() != p.set.len() || self.picks.set != p.set;
        self.dirty.next |= self.picks.set != p.set;
        self.picks = p;
        self.name_of_pick();
        let _ = e;
    }
    fn reveal(&mut self, e: &Env) {
        if let Some(i) = self.picks.lead.filter(|i| *i < self.items.len()) {
            let r = self.grid.of(i);
            let _ = self.scroll.show(r.y - 6.0, r.bottom() + 6.0, e.motion.follow());
        }
    }
    /// For the preview: go on to what is next, and say what that is.
    pub fn step(&mut self, e: &Env, s: Step) -> Option<Item> {
        let mut p = self.picks.clone();
        p.step(s, &self.grid, false);
        let changed: Vec<usize> = self.picks.set.symmetric_difference(&p.set).copied().collect();
        changed.into_iter().for_each(|i| self.spoil(i));
        self.picks = p;
        self.dirty.bars = true;
        self.dirty.next = true;
        self.reveal(e);
        self.items.get(self.picks.lead?).cloned()
    }

    // Doing things.

    fn work(&mut self, e: &Env, j: Job, name: bool) {
        let (h, link) = (self.h(), e.link.clone());
        folder::work(h, j, move |d: Done| {
            link.send(move |a| {
                if let Some((b, e)) = a.browser(h) {
                    e.moved(&went(&d.undo));
                    if let Some(u) = d.undo {
                        b.undo.push(u);
                    }
                    if !d.made.is_empty() {
                        b.want = Some((d.made, name));
                    }
                    b.ask(e);
                }
            });
        });
    }
    fn open(&mut self, e: &mut Env, apart: bool) -> Result<()> {
        let v: Vec<Item> = self.chosen().into_iter().cloned().collect();
        if self.place == Place::Bin {
            return Ok(());
        }
        if let [i] = &v[..] {
            // A shortcut to a folder leads there, and stays in this window.
            let to = if i.kind == Kind::Link { apps::link_target(&i.path).filter(|t| Path::new(t).is_dir()) } else { i.folder().then(|| i.path.clone()) };
            if let Some(d) = to {
                if apart && self.ask.is_none() {
                    e.wishes.push(Wish::Window(d));
                    return Ok(());
                }
                return self.go(e, Place::Dir(d));
            }
        }
        if self.ask.is_some() {
            return self.take(e);
        }
        for i in v {
            if i.folder() {
                e.wishes.push(Wish::Window(i.path));
            } else {
                util::thread("open", move || {
                    util::open(&i.path);
                });
            }
        }
        Ok(())
    }
    fn close_edit(&mut self) {
        if let Some(d) = self.edit.take() {
            if let (What::Name, Some(q)) = (&d.what, &mut self.ask) {
                q.name = d.text;
            }
            self.dirty.field = true;
            self.dirty.bars = true;
        }
    }
    fn rename(&mut self) {
        let [i] = self.chosen()[..] else { return };
        if self.place == Place::Bin {
            return;
        }
        let (path, name, folder) = (i.path.clone(), i.name.clone(), i.folder());
        let mut t = TextBox::new(&name);
        // The name without its ending, which one rarely wants to change.
        let stem = if folder { name.chars().count() } else { name.rfind('.').filter(|n| *n > 0).map_or(name.chars().count(), |n| name[..n].chars().count()) };
        (t.anchor, t.caret) = (0, stem);
        self.edit = Some(Edit { what: What::Rename(path), text: t });
        self.dirty.field = true;
    }
    /// Take what was typed.
    fn finish(&mut self, e: &mut Env) -> Result<()> {
        let Some(d) = self.edit.take() else { return Ok(()) };
        self.dirty.field = true;
        self.dirty.bars = true;
        match d.what {
            What::Rename(p) => {
                let new = d.text.text.trim().trim_end_matches('.').to_string();
                let old = Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if new != old && allowed(&new) {
                    self.work(e, Job::Rename(p, new), false);
                }
                Ok(())
            }
            What::Name => {
                if let Some(q) = &mut self.ask {
                    q.name = d.text;
                }
                self.take(e)
            }
            What::Search => {
                self.edit = Some(d);
                if !self.items.is_empty() && self.picks.set.is_empty() {
                    self.pick(e, Picks::one(0));
                }
                self.open(e, false)
            }
            What::Path => {
                let t = util::expand(d.text.text.trim().trim_matches('"'));
                let p = Path::new(&t);
                if p.is_dir() {
                    return self.go(e, Place::Dir(t));
                }
                if let Some(dir) = p.parent().filter(|_| p.is_file()) {
                    let dir = dir.to_string_lossy().into_owned();
                    self.go(e, Place::Dir(dir))?;
                    self.want = Some((vec![t], false));
                }
                Ok(())
            }
        }
    }
    fn act(&mut self, e: &mut Env, a: Do) -> Result<()> {
        match a {
            Do::Shut | Do::Leave => self.leave(e),
            Do::Take => self.take(e)?,
            Do::Name => self.write_name(false),
            Do::Types => self.types_menu(e)?,
            Do::Type(n) => {
                if let Some(q) = &mut self.ask {
                    q.a.at = n;
                }
                self.arrange(e);
            }
            Do::Theirs => self.theirs(e),
            // A window that waits for an answer is not put away.
            Do::Small if self.ask.is_some() => {}
            Do::Small => self.s.command(SC_MINIMIZE),
            Do::Big => self.s.command(if self.s.big() { SC_RESTORE } else { SC_MAXIMIZE }),
            Do::Go(p) => self.go(e, p)?,
            Do::Back => {
                if let Some((p, y)) = self.back.pop() {
                    self.next.push((self.place.clone(), self.scroll.goal()));
                    if let (Some(d), Place::Dir(_)) = (self.dir(), &p) {
                        self.want = Some((vec![d.to_string()], false));
                    }
                    self.travel(e, p, false, y)?;
                }
            }
            Do::Next => {
                if let Some((p, y)) = self.next.pop() {
                    self.back.push((self.place.clone(), self.scroll.goal()));
                    self.travel(e, p, true, y)?;
                }
            }
            Do::Up => {
                if let Some(d) = self.dir().map(String::from) {
                    if let Some(p) = Path::new(&d).parent() {
                        let p = p.to_string_lossy().into_owned();
                        self.go(e, Place::Dir(p))?;
                        // Where one came from is easy to find.
                        self.want = Some((vec![d], false));
                    }
                }
            }
            Do::View(v) => {
                if v != self.keep.view {
                    self.keep.view = v;
                    self.change(e)?;
                }
            }
            Do::Zoom(d) => {
                let z = (self.keep.zoom as i32 + d).clamp(0, ICONS.len() as i32 - 1) as usize;
                if z != self.keep.zoom {
                    self.keep.zoom = z;
                    self.names.clear();
                    if self.keep.view == View::Icons {
                        self.change(e)?;
                    }
                }
            }
            Do::Sort(by) => {
                self.keep.order = self.keep.order.choose(by);
                self.keep.save();
                self.arrange_cols();
                self.arrange(e);
            }
            Do::Hidden => {
                self.keep.hidden ^= true;
                self.keep.save();
                self.arrange_cols();
                self.arrange(e);
            }
            Do::SortMenu => {
                let o = self.keep.order;
                let mut v = vec![Entry::Head(tr("Sort by").into())];
                v.extend([(By::Name, tr("Name")), (By::Date, tr("Date modified")), (By::Size, tr("Size")), (By::Kind, tr("Kind"))].map(|(b, n)| tick(o.by == b, n, Do::Sort(b))));
                if self.keep.view == View::Icons {
                    v.push(Entry::Line);
                    v.push(entry(g::ADD, tr("Bigger icons"), "Ctrl +", Do::Zoom(1)));
                    v.push(entry('\u{E738}', tr("Smaller icons"), "Ctrl −", Do::Zoom(-1)));
                }
                let r = self.top.spots.iter().find(|s| s.act == Do::SortMenu).map_or(Rect::default(), |s| s.r);
                self.pop(e, (r.right(), r.bottom() + 6.0), true, v)?;
            }
            Do::MoreMenu => {
                let mut v = vec![];
                if self.ask.is_some() {
                    v.push(entry(g::NEW_WINDOW, tr("Ask with the Windows dialog"), "", Do::Theirs));
                    v.push(Entry::Line);
                }
                if self.dir().is_some() {
                    v.push(entry('\u{E8F4}', tr("New folder"), "Ctrl+Shift+N", Do::NewFolder));
                    v.push(entry(g::PASTE, tr("Paste"), "Ctrl+V", Do::Paste));
                    v.push(Entry::Line);
                }
                if self.undo.last().is_some() {
                    v.push(entry(g::UNDO, tr("Undo"), "Ctrl+Z", Do::Undo));
                }
                v.push(entry(g::ADD, tr("New tab"), "Ctrl+T", Do::NewTab));
                v.push(entry(g::ALL, tr("Select all"), "Ctrl+A", Do::All));
                v.push(tick(self.keep.hidden, tr("Show hidden files"), Do::Hidden));
                if let Some(d) = self.dir().map(String::from) {
                    v.push(Entry::Line);
                    v.push(self.pin_entry(&d));
                    v.push(entry('\u{E756}', tr("Open in Terminal"), "", Do::Terminal));
                    v.push(entry(g::COPY, tr("Copy as path"), "", Do::CopyPath));
                }
                if self.place == Place::Bin {
                    v.push(Entry::Line);
                    v.push(entry(g::DELETE, tr("Empty Recycle Bin…"), "", Do::Empty));
                }
                let r = self.top.spots.iter().find(|s| s.act == Do::MoreMenu).map_or(Rect::default(), |s| s.r);
                self.pop(e, (r.right(), r.bottom() + 6.0), true, v)?;
            }
            Do::Search => {
                if !matches!(self.edit, Some(Edit { what: What::Search, .. })) {
                    self.edit = Some(Edit { what: What::Search, text: TextBox::default() });
                }
                self.dirty.bars = true;
                self.dirty.field = true;
            }
            Do::NoSearch => {
                self.close_edit();
                self.arrange(e);
            }
            Do::NewFolder => {
                if let Some(d) = self.dir().map(String::from) {
                    let name = free_name(tr("New folder"), "", |n| Path::new(&d).join(n).exists());
                    self.work(e, Job::NewFolder(d, name), true);
                }
            }
            Do::Open => self.open(e, false)?,
            Do::OpenNew => self.open(e, true)?,
            Do::Look => {
                if let Some(i) = self.picks.lead.or(self.picks.set.first().copied()).and_then(|i| self.items.get(i)).filter(|_| self.place != Place::Bin) {
                    e.wishes.push(Wish::Look(self.h(), i.clone()));
                }
            }
            Do::Copy | Do::Cut => {
                let v = self.paths();
                if !v.is_empty() && self.place != Place::Bin {
                    let was = std::mem::take(&mut self.cut);
                    if clipboard::put_files(self.h(), &v, a == Do::Cut) && a == Do::Cut {
                        self.cut = v;
                    }
                    if !(was.is_empty() && self.cut.is_empty()) {
                        self.scroll.spoil();
                    }
                }
            }
            Do::Paste => {
                if let (Some(d), Some((v, cut))) = (self.dir().map(String::from), clipboard::files(self.h())) {
                    self.work(e, if cut { Job::Move(v, d) } else { Job::Copy(v, d) }, false);
                    if cut {
                        clipboard::clear(self.h());
                        self.cut.clear();
                    }
                }
            }
            Do::CopyPath => {
                let mut v = self.paths();
                if v.is_empty() {
                    v.extend(self.dir().map(String::from));
                }
                clipboard::write(self.h(), &clipboard::Clip::Text(v.join("\r\n")));
            }
            Do::Rename => self.rename(),
            Do::Pack => {
                let v = self.paths();
                if let (Some(d), Some(f)) = (self.dir(), v.first()) {
                    let stem = if v.len() == 1 { util::file_stem(f) } else { tr("Archive").into() };
                    let to = Path::new(d).join(free_name(&stem, "zip", |n| Path::new(d).join(n).exists()));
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
                    let gone = a == Do::Erase || self.place == Place::Bin;
                    self.work(e, if gone { Job::Erase(v) } else { Job::Bin(v) }, false);
                }
            }
            Do::Restore => {
                let v = self.paths();
                if !v.is_empty() {
                    self.work(e, Job::Restore(v), false);
                }
            }
            Do::Empty => {
                let (h, link) = (self.h(), e.link.clone());
                util::thread("bin", move || {
                    util::ask_empty_bin(h);
                    link.send(move |a| {
                        if let Some((b, e)) = a.browser(h) {
                            b.ask(e);
                        }
                    });
                });
            }
            Do::Undo => {
                if let Some(j) = self.undo.pop() {
                    let (h, link) = (self.h(), e.link.clone());
                    folder::work(h, j, move |d| {
                        link.send(move |a| {
                            if let Some((b, e)) = a.browser(h) {
                                e.moved(&went(&d.undo));
                                b.want = Some((d.made, false)).filter(|w| !w.0.is_empty());
                                b.ask(e);
                            }
                        });
                    });
                }
            }
            Do::Properties | Do::OpenWith => {
                let mut v = self.paths();
                if v.is_empty() {
                    v.extend(self.dir().map(String::from));
                }
                let (h, verb) = (self.h(), if a == Do::Properties { "properties" } else { "openas" });
                e.later(move || {
                    folder::verb(h, &v, verb);
                });
            }
            Do::More => {
                let (h, v) = (self.h(), self.paths());
                let (x, y) = util::cursor();
                e.later(move || {
                    folder::menu(h, &v, x, y);
                });
            }
            Do::Wall => {
                if let [i] = &self.chosen()[..] {
                    super::desk::set_wall(i, e.desk);
                }
            }
            Do::Offer(n) => {
                if let Some((_, o)) = self.offers.take() {
                    let (x, y) = util::cursor();
                    o.choose(n, x, y);
                    self.news = Some((Instant::now(), self.all.iter().map(|i| i.path.clone()).collect()));
                }
            }
            Do::Tab(i) => self.show_tab(e, i)?,
            Do::ShutTab(i) => self.shut_tab(e, i)?,
            Do::NewTab => {
                let home = folder::known(Known::Home).map_or(Place::Recents, Place::Dir);
                self.add_tab(e, home)?;
            }
            Do::OpenTab => {
                if let [i] = &self.chosen()[..] {
                    if i.folder() {
                        let p = Place::Dir(i.path.clone());
                        self.add_tab(e, p)?;
                    }
                }
            }
            Do::Tag(n) => {
                let v = self.paths();
                let on = !v.iter().all(|p| e.tags.of(p) & (1 << n) != 0);
                e.tag(&v, n, on);
            }
            Do::All => self.pick(e, Picks::many(0..self.items.len())),
            Do::Pin(p) => {
                self.keep.pins.push(p);
                self.keep_pins();
                self.dirty.side = true;
            }
            Do::Unpin(p) => {
                self.keep.pins.retain(|x| !same(x, &p));
                self.keep_pins();
                self.dirty.side = true;
            }
            Do::Terminal => {
                if let Some(d) = self.dir().map(String::from) {
                    util::terminal(&d);
                }
            }
        }
        Ok(())
    }
    /// The same things in another view: they stay chosen and in sight.
    fn change(&mut self, e: &mut Env) -> Result<()> {
        self.keep.save();
        e.forget();
        self.close_edit();
        let old = std::mem::replace(&mut self.page, e.gfx.compositor.CreateContainerVisual()?);
        self.s.root.Children()?.InsertAbove(&self.page, &old)?;
        for v in [&self.pointed.visual, &self.band.visual].into_iter().chain(self.lines.iter().map(|l| &l.visual)) {
            old.Children()?.Remove(v)?;
        }
        old.Children()?.Remove(&self.info.layer.visual)?;
        fade(&old, None, 0.0, e.motion.content_out(), Duration::ZERO)?;
        self.leaving.push((old, Instant::now()));
        self.s.timer(4, Some(260));
        self.pointed.hide(Duration::ZERO)?;
        self.clear_cols();
        self.fresh_page(e)?;
        self.fill_cols(e)?;
        self.lay_out()?;
        self.dirty.next = true;
        if let Some(i) = self.picks.lead {
            let r = self.grid.of(i);
            self.scroll.show(r.y - 6.0, r.bottom() + 6.0, None)?;
        }
        self.dirty.bars = true;
        self.dirty.size = true;
        fade(&self.page, Some(0.0), 1.0, e.motion.content_in(), Duration::ZERO)
    }

    fn pin_entry(&self, d: &str) -> Entry<Do> {
        if self.keep.pins.iter().any(|p| same(p, d)) {
            entry(g::UNPIN, tr("Remove from sidebar"), "", Do::Unpin(d.into()))
        } else {
            entry(g::PIN, tr("Add to sidebar"), "", Do::Pin(d.into()))
        }
    }
    fn pop(&mut self, e: &Env, at: (f32, f32), right: bool, v: Vec<Entry<Do>>) -> Result<()> {
        self.close_menu(e)?;
        let m = Menu::open(e, &self.s, at, right, v)?;
        kit::above(&self.s.root, &m.glass.root)?;
        self.menu = Some(m);
        self.hover.hide(Duration::ZERO)?;
        self.hold();
        Ok(())
    }
    fn close_menu(&mut self, e: &Env) -> Result<()> {
        if let Some(m) = self.menu.take() {
            m.leave(e.motion.content_out())?;
            self.gone.push(m);
            self.s.timer(4, Some(260));
            self.hold();
        }
        Ok(())
    }
    fn context(&mut self, e: &Env, at: (f32, f32)) -> Result<()> {
        let v: Vec<Item> = self.chosen().into_iter().cloned().collect();
        let mut m = vec![];
        if v.is_empty() {
            if self.dir().is_some() {
                m.push(entry('\u{E8F4}', tr("New folder"), "Ctrl+Shift+N", Do::NewFolder));
                m.push(sub(g::ADD, tr("New"), vec![]));
                m.push(entry(g::PASTE, tr("Paste"), "Ctrl+V", Do::Paste));
                m.push(Entry::Line);
                m.push(entry('\u{E756}', tr("Open in Terminal"), "", Do::Terminal));
                m.push(sub(g::APPS, tr("From your apps"), vec![]));
                m.push(entry(g::INFO, tr("Properties"), "Alt+Enter", Do::Properties));
                m.push(Entry::Line);
            }
            if self.place == Place::Bin {
                m.push(entry(g::DELETE, tr("Empty Recycle Bin…"), "", Do::Empty));
                m.push(Entry::Line);
            }
            m.push(tick(self.keep.view == View::Icons, tr("As icons"), Do::View(View::Icons)));
            m.push(tick(self.keep.view == View::List, tr("As a list"), Do::View(View::List)));
            m.push(tick(self.keep.view == View::Columns, tr("As columns"), Do::View(View::Columns)));
            m.push(tick(self.keep.hidden, tr("Show hidden files"), Do::Hidden));
        } else if self.place == Place::Bin {
            m.push(entry(g::UNDO, tr("Put back"), "", Do::Restore));
            m.push(Entry::Line);
            m.push(entry(g::DELETE, tr("Delete for good…"), "", Do::Erase));
        } else {
            m.push(entry(g::OPEN, tr("Open"), "Enter", Do::Open));
            if let [i] = &v[..] {
                if i.folder() {
                    m.push(entry(g::ADD, tr("Open in new tab"), "", Do::OpenTab));
                    m.push(entry(g::NEW_WINDOW, tr("Open in new window"), "", Do::OpenNew));
                } else {
                    m.push(entry(g::APPS, tr("Open with…"), "", Do::OpenWith));
                }
                if i.kind == Kind::Image || i.kind == Kind::Video && e.desk {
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
            } else if self.dir().is_some() {
                m.push(entry('\u{F012}', tr("Compress"), "", Do::Pack));
            }
            if let [i] = &v[..] {
                if i.folder() {
                    m.push(self.pin_entry(&i.path));
                }
            }
            m.push(Entry::Line);
            m.extend(TAGS.iter().enumerate().map(|(n, t)| Entry::Dot { color: rgb(t.1), on: v.iter().all(|i| e.tags.of(&i.path) & (1 << n) != 0), act: Do::Tag(n) }));
            m.push(Entry::Line);
            m.push(entry(g::INFO, tr("Properties"), "Alt+Enter", Do::Properties));
            m.push(sub(g::MORE, tr("From your apps"), vec![]));
            m.push(Entry::Line);
            m.push(entry(g::DELETE, tr("Move to Recycle Bin"), "Del", Do::Bin));
        }
        self.pop(e, at, false, m)?;
        let dir = self.dir().map(String::from);
        if self.place != Place::Bin && (!v.is_empty() || dir.is_some()) {
            let (h, link, turn) = (self.h(), e.link.clone(), self.offers.as_ref().map_or(1, |o| o.0 + 1));
            let paths: Vec<String> = v.into_iter().map(|i| i.path).collect();
            let empty = dir.filter(|_| paths.is_empty());
            let o = offers::ask(h, &paths, empty.as_deref(), move |o| {
                link.send(move |a| {
                    if let Some((b, e)) = a.browser(h).filter(|(b, _)| b.offers.as_ref().is_some_and(|o| o.0 == turn)) {
                        let _ = b.offered(e, o);
                    }
                });
            });
            self.offers = Some((turn, o));
        }
        Ok(())
    }
    fn offered(&mut self, e: &Env, v: Vec<Offer>) -> Result<()> {
        let some = !self.picks.set.is_empty();
        let Some(m) = &mut self.menu else { return Ok(()) };
        kit::fill_offers(m, e, &self.s, v, Do::Offer, some.then_some(Do::More))
    }

    // What happens.

    pub fn event(&mut self, e: &mut Env, ev: Ev) -> Result<()> {
        match ev {
            Ev::Size => {
                if self.s.measure() {
                    if !self.s.big() {
                        self.keep.size = (self.s.w, self.s.hgt);
                    }
                    if self.menu.is_some() {
                        self.close_menu(e)?;
                    }
                    self.dirty = Dirty::ALL;
                    self.lay_out()?;
                }
            }
            Ev::Active(on) => {
                self.active = on;
                self.dirty.side = true;
                self.dirty.bars = true;
                let v: Vec<usize> = self.picks.set.iter().copied().take(400).collect();
                v.into_iter().for_each(|i| self.spoil(i));
                if !on {
                    self.close_menu(e)?;
                }
            }
            Ev::Close => {
                self.keep.save();
                self.leave(e);
            }
            Ev::Move(x, y) => {
                let p = self.s.point(x, y);
                self.pointer = Some(p);
                self.moved(e, p)?;
            }
            Ev::Leave => {
                self.pointer = None;
                self.hover.hide(Duration::from_millis(80))?;
                self.pointed.hide(Duration::from_millis(80))?;
                self.light(false);
                if let Some(m) = &mut self.menu {
                    m.hover(e, &self.s, None)?;
                }
            }
            Ev::Press(b, x, y, twice) => {
                let p = self.s.point(x, y);
                self.pointer = Some(p);
                self.pressed(e, b, p, twice)?;
            }
            Ev::Release(b, x, y) => {
                let p = self.s.point(x, y);
                self.released(e, b, p)?;
            }
            Ev::Lost => {
                self.press = None;
                self.band.hide(Duration::from_millis(120))?;
                self.s.timer(2, None);
            }
            Ev::Wheel(d, x, y) => {
                if held(VK_CONTROL) {
                    return self.act(e, Do::Zoom(d.signum()));
                }
                self.close_menu(e)?;
                let x = self.s.point(x, y).0;
                if let Some(s) = self.wheel_col(x) {
                    s.wheel(d, &e.motion)?;
                    self.look_under();
                    return Ok(());
                }
                self.scroll.wheel(d, &e.motion)?;
                self.scrolled()?;
            }
            Ev::Key(k) => self.key(e, k)?,
            Ev::Char(c) => self.char(e, c)?,
            Ev::Timer(1) => {
                self.s.timer(1, None);
                if !matches!(self.press, Some(Press::Bar(..))) {
                    self.scroll.hide_bar()?;
                }
            }
            Ev::Timer(2) => {
                // A rubber band that reaches the edge pulls the content along.
                if let (Some(Press::Band(..)), Some((x, y))) = (&self.press, self.pointer) {
                    let (top, low) = (self.pads().0, self.s.hgt - self.low());
                    let d = if y < top { y - top } else { (y - low).max(0.0) };
                    if d != 0.0 && self.scroll.by(d.clamp(-40.0, 40.0) * 0.7, None)? {
                        self.scrolled()?;
                        self.moved(e, (x, y))?;
                    }
                }
            }
            Ev::Timer(3) => {
                // Held over a folder for a moment: it opens, as if it were on a spring.
                self.s.timer(3, None);
                if let Some((d, Some(r))) = self.drop_on.clone() {
                    self.drop_on = None;
                    if let Some(i) = (0..self.tabs.len()).find(|i| self.tabs.len() > 1 && r == self.tab_place(*i)) {
                        return self.show_tab(e, i);
                    }
                    self.go(e, Place::Dir(d))?;
                }
            }
            Ev::Timer(4) => {
                self.s.timer(4, None);
                for (v, _) in self.leaving.drain(..) {
                    self.s.root.Children()?.Remove(&v)?;
                }
                for m in self.gone.drain(..) {
                    self.s.root.Children()?.Remove(&m.glass.root)?;
                }
            }
            Ev::Timer(5) => {
                self.s.timer(5, None);
                self.search(e);
            }
            Ev::Timer(6) => self.still_asked(e),
            Ev::Timer(_) | Ev::Settings | Ev::Ask(..) | Ev::Screen | Ev::Shell | Ev::Around => {}
            Ev::Drag(at) => self.dragged(e, at.map(|p| self.s.point(p.0, p.1)))?,
            Ev::Drop(v, moves, x, y) => {
                let to = self.target(self.s.point(x, y)).map(|t| t.0);
                self.dragged(e, None)?;
                match to {
                    Some(t) if t == "bin" => self.work(e, Job::Bin(v), false),
                    Some(t) if t.starts_with("tag:") => e.tag(&v, t[4..].parse().unwrap_or(0), true),
                    Some(t) => {
                        let here = self.dir().is_some_and(|d| same(d, &t));
                        let (h, link) = (self.h(), e.link.clone());
                        folder::work(h, if moves { Job::Move(v, t) } else { Job::Copy(v, t) }, move |d| {
                            link.send(move |a| {
                                if let Some((b, e)) = a.browser(h) {
                                    e.moved(&went(&d.undo));
                                    b.undo.extend(d.undo);
                                    if here {
                                        b.want = Some((d.made, false)).filter(|w| !w.0.is_empty());
                                    }
                                    b.ask(e);
                                }
                            });
                        });
                    }
                    None => {}
                }
            }
        }
        Ok(())
    }
    fn scrolled(&mut self) -> Result<()> {
        self.scroll.show_bar()?;
        self.s.timer(1, Some(900));
        self.dirty.field = true;
        self.look_under();
        Ok(())
    }
    /// The light under the pointer, after something other than the pointer has moved.
    fn look_under(&mut self) {
        let _ = self.pointed.hide(Duration::ZERO);
    }
    fn light(&mut self, on: bool) {
        if self.over_lights != on {
            self.over_lights = on;
            let _ = self.lights.paint(&self.s, &self.palette_of_lights(), 24.0, 21.0, on, self.active);
        }
    }
    fn palette_of_lights(&self) -> Palette {
        Palette::new(self.dark, rgb(0x3b9cff), 0.5)
    }
    fn spot_at(&self, x: f32, y: f32) -> Option<&Spot<Do>> {
        self.side.spots.iter().chain(&self.top.spots).chain(&self.foot.spots).find(|s| s.r.contains(x, y))
    }
    fn moved(&mut self, e: &mut Env, (x, y): (f32, f32)) -> Result<()> {
        let k = self.s.scale;
        if let Some(m) = &mut self.menu {
            return m.hover(e, &self.s, Some((x, y)));
        }
        match self.press.clone() {
            Some(Press::Item(i, _)) if (x - self.from.0).hypot(y - self.from.1) > 5.0 => {
                self.press = None;
                capture(None);
                if self.place != Place::Bin {
                    self.carry(e, i);
                }
                return Ok(());
            }
            Some(Press::Band(from, was)) => {
                let (cx, cy) = self.scroll.at(x, y);
                let r = rect(from.0.min(cx), from.1.min(cy), (cx - from.0).abs(), (cy - from.1).abs());
                if r.w < 3.0 && r.h < 3.0 {
                    return Ok(());
                }
                let mut p = Picks::many(self.grid.touched(r));
                if !was.set.is_empty() {
                    // With Ctrl what was chosen before stays, and what is touched changes sides.
                    p = Picks::many(was.set.symmetric_difference(&p.set).copied());
                }
                self.pick(e, p);
                let v = self.view_rect();
                let seen = self.scroll.seen(r);
                let top = self.pads().0;
                let (y0, y1) = (seen.y.max(top - 4.0), seen.bottom().min(self.s.hgt - self.low() + 4.0));
                let seen = rect(seen.x.max(v.x), y0, seen.right().min(v.right()) - seen.x.max(v.x), (y1 - y0).max(0.0));
                return self.band.go(self.px(seen), 4.0 * k, None, Duration::ZERO);
            }
            Some(Press::Bar(from, at)) => {
                self.scroll.drag(from, y - at)?;
                self.scroll.show_bar()?;
                self.dirty.field = true;
                return Ok(());
            }
            Some(Press::Text(r, size)) => {
                if let Some(d) = &mut self.edit {
                    let shift = kit::shift(&e.gfx.shared, &d.text, r.w, size);
                    let at = e.gfx.shared.char_at(&d.text.text, size, 400, x - r.x + shift);
                    d.text.place(at, true);
                    self.dirty.field = true;
                    self.dirty.bars |= d.what == What::Search;
                }
                return Ok(());
            }
            Some(Press::Spot(Do::Tab(i), _)) if (x - self.from.0).abs() > 9.0 => {
                self.show_tab(e, i)?;
                self.hover.squeeze(0.0, None)?;
                self.press = Some(Press::Tab);
                return self.hover.hide(Duration::ZERO);
            }
            Some(Press::Width(n)) => {
                self.col_width((x - SIDE + self.off) / n as f32);
                self.grid = self.make_grid();
                self.spoil_cols();
                self.scroll.spoil();
                return self.lay_cols(None);
            }
            Some(Press::Tab) => {
                let w = self.tab_place(1).x - self.tab_place(0).x;
                let to = (((x - self.tab_place(0).x) / w).floor().max(0.0) as usize).min(self.tabs.len() - 1);
                if to != self.tab {
                    let t = self.tabs.remove(self.tab);
                    self.tabs.insert(to, t);
                    self.tab = to;
                    self.dirty.bars = true;
                }
                return Ok(());
            }
            Some(Press::Spot(_, r)) => {
                if !r.contains(x, y) {
                    self.hover.hide(Duration::from_millis(80))?;
                }
            }
            _ => {}
        }
        self.light(self.lights.all().inset(-6.0, -6.0).contains(x, y));
        win::wide_cursor(self.on_line(x, y).is_some());
        win::text_cursor(self.edit.is_some() && self.text_at.0.inset(-6.0, 0.0).contains(x, y));
        let light = self.spot_at(x, y).filter(|s| s.glow >= 0.0).map(|s| (s.r, s.glow));
        match light {
            Some((r, q)) => self.hover.go(self.px(r), q * k, None, Duration::from_millis(60))?,
            None => self.hover.hide(Duration::from_millis(80))?,
        }
        if self.scroll.on_bar(x, y) {
            self.s.timer(1, Some(900));
        }
        if let Some((w, i, r)) = self.other_at(x, y).filter(|_| light.is_none() && self.on_line(x, y).is_none()) {
            let lead = i.is_some_and(|i| matches!(w, Which::Way(_)) && self.col(w).is_some_and(|c| c.leads(i)));
            return match i.filter(|_| !lead) {
                Some(_) => self.pointed.go(self.px(r.inset(0.0, 1.0)), 7.0 * k, None, Duration::from_millis(60)),
                None => self.pointed.hide(Duration::from_millis(80)),
            };
        }
        let item = self.scroll.inside(x, y).filter(|_| light.is_none()).and_then(|(a, b)| self.grid.at(a, b)).filter(|i| !self.picks.has(*i));
        match item {
            Some(i) => {
                let r = self.scroll.seen(self.grid.of(i));
                let r = if self.keep.view == View::Icons { r.inset(3.0, 2.0) } else { r.inset(0.0, 1.0) };
                self.pointed.go(self.px(r), if self.keep.view == View::Icons { 12.0 } else { 7.0 } * k, None, Duration::from_millis(60))
            }
            None => self.pointed.hide(Duration::from_millis(80)),
        }
    }
    fn pressed(&mut self, e: &mut Env, b: Button, (x, y): (f32, f32), twice: bool) -> Result<()> {
        self.from = (x, y);
        if let Some(m) = &self.menu {
            let inside = m.covers(x, y);
            if !inside {
                self.close_menu(e)?;
                // A click that closes a menu does nothing else, except for opening the next one.
                if b != Button::Right {
                    return Ok(());
                }
            } else {
                return Ok(());
            }
        }
        if b == Button::Left && self.edit.is_some() && self.text_at.0.inset(-6.0, -4.0).contains(x, y) {
            let (r, size) = self.text_at;
            if let Some(d) = &mut self.edit {
                if twice {
                    d.text.select_all();
                } else {
                    let shift = kit::shift(&e.gfx.shared, &d.text, r.w, size);
                    d.text.place(e.gfx.shared.char_at(&d.text.text, size, 400, x - r.x + shift), held(VK_SHIFT));
                    self.press = Some(Press::Text(r, size));
                    capture(Some(self.h()));
                }
            }
            self.dirty.field = true;
            self.dirty.bars = true;
            return Ok(());
        }
        if matches!(self.edit, Some(Edit { what: What::Rename(_), .. })) {
            self.finish(e)?;
        } else if matches!(self.edit, Some(Edit { what: What::Path | What::Name, .. })) {
            self.close_edit();
        }
        if b == Button::Left && self.scroll.on_bar(x, y) {
            let h = self.scroll.handle();
            if !h.contains(h.cx(), y) {
                let to = self.scroll.goal() + if y < h.y { -1.0 } else { 1.0 } * self.s.hgt * 0.8;
                self.scroll.to(to, e.motion.follow())?;
            }
            self.press = Some(Press::Bar(self.scroll.goal(), y));
            capture(Some(self.h()));
            return self.scroll.show_bar();
        }
        if self.lights.all().contains(x, y) {
            if let Some(i) = self.lights.r.iter().position(|r| r.contains(x, y)).filter(|_| b == Button::Left) {
                self.press = Some(Press::Spot([Do::Shut, Do::Small, Do::Big][i].clone(), self.lights.r[i]));
            }
            return Ok(());
        }
        if let Some((a, r)) = self.spot_at(x, y).map(|s| (s.act.clone(), s.r)) {
            match (b, &a) {
                (Button::Right, Do::Go(Place::Dir(d))) if x < SIDE && self.keep.pins.iter().any(|p| same(p, d)) => return self.pop(e, (x, y), false, vec![self.pin_entry(d)]),
                (Button::Right, _) => return Ok(()),
                (Button::Middle, Do::Go(p)) => {
                    let p = p.clone();
                    return self.add_tab(e, p);
                }
                (Button::Middle, Do::Tab(i) | Do::ShutTab(i)) => {
                    let i = *i;
                    return self.shut_tab(e, i);
                }
                // Menus open on the press, as they do on a Mac.
                (_, Do::SortMenu | Do::MoreMenu | Do::Types) => return self.act(e, a),
                _ => {}
            }
            self.press = Some(Press::Spot(a, r));
            capture(Some(self.h()));
            return self.hover.squeeze(1.0 * self.s.scale, e.motion.feedback());
        }
        if let Some(n) = self.on_line(x, y).filter(|_| b == Button::Left) {
            self.press = Some(Press::Width(n));
            capture(Some(self.h()));
            return Ok(());
        }
        if self.in_columns() && twice && b == Button::Left {
            // The columns have moved since the first click, so this one is about the same thing, wherever that is now.
            return if self.chosen().iter().all(|i| i.folder()) { Ok(()) } else { self.open(e, false) };
        }
        if let Some((w, i, _)) = self.other_at(x, y) {
            self.become_col(e, w)?;
            self.pick(e, i.map(Picks::one).unwrap_or_default());
            match (b, i) {
                (Button::Left, Some(i)) => {
                    self.press = Some(Press::Item(i, false));
                    capture(Some(self.h()));
                }
                (Button::Right, _) => self.context(e, (x, y))?,
                (Button::Middle, Some(_)) => self.act(e, Do::OpenTab)?,
                _ => {}
            }
            return Ok(());
        }
        let Some((cx, cy)) = self.scroll.inside(x, y) else { return Ok(()) };
        let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
        match (self.grid.at(cx, cy), b) {
            (Some(i), Button::Left) if twice && !ctrl && !shift => {
                self.pick(e, Picks::one(i));
                self.press = None;
                self.open(e, false)?;
            }
            (Some(i), Button::Left) => {
                self.pointed.hide(Duration::from_millis(60))?;
                let was = self.picks.has(i);
                let mut p = self.picks.clone();
                match () {
                    _ if ctrl => p.flip(i),
                    _ if shift => p.reach(i),
                    _ if was => p.lead = Some(i),
                    _ => p = Picks::one(i),
                }
                self.pick(e, p);
                self.press = Some(Press::Item(i, was && !ctrl && !shift));
                capture(Some(self.h()));
            }
            (Some(i), Button::Right) => {
                if !self.picks.has(i) {
                    self.pick(e, Picks::one(i));
                }
                self.pointed.hide(Duration::ZERO)?;
                self.context(e, (x, y))?;
            }
            (Some(i), Button::Middle) => {
                self.pick(e, Picks::one(i));
                if self.items[i].folder() {
                    self.act(e, Do::OpenTab)?;
                } else {
                    self.open(e, true)?;
                }
            }
            (None, Button::Left) => {
                let was = if ctrl { self.picks.clone() } else { Picks::default() };
                self.pick(e, was.clone());
                self.press = Some(Press::Band((cx, cy), was));
                capture(Some(self.h()));
                self.s.timer(2, Some(16));
            }
            (None, Button::Right) => {
                self.pick(e, Picks::default());
                self.context(e, (x, y))?;
            }
            _ => {}
        }
        Ok(())
    }
    fn released(&mut self, e: &mut Env, b: Button, (x, y): (f32, f32)) -> Result<()> {
        if let Some(m) = &mut self.menu {
            // Let go where it was pressed to open it: it stays. Let go over an entry: that is it.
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
            Some(Press::Spot(a, r)) => {
                self.hover.squeeze(0.0, e.motion.feedback())?;
                if r.contains(x, y) {
                    self.act(e, a)?;
                }
            }
            Some(Press::Item(i, true)) => self.pick(e, Picks::one(i)),
            Some(Press::Band(..)) => {
                self.band.hide(Duration::from_millis(120))?;
                self.s.timer(2, None);
            }
            Some(Press::Bar(..)) => self.s.timer(1, Some(900)),
            Some(Press::Width(_)) => self.keep.save(),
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
        if self.edit.is_some() {
            let h = self.h();
            let d = self.edit.as_mut().unwrap();
            match key {
                VK_ESCAPE if d.what == What::Name => {
                    self.leave(e);
                    return Ok(());
                }
                VK_TAB if d.what == What::Name => {
                    self.close_edit();
                    if self.picks.set.is_empty() && !self.items.is_empty() {
                        self.pick(e, Picks::one(0));
                    }
                    return Ok(());
                }
                VK_ESCAPE => {
                    let search = d.what == What::Search;
                    self.close_edit();
                    if search {
                        self.arrange(e);
                    }
                    return Ok(());
                }
                VK_RETURN => return self.finish(e),
                // From the field into what was found.
                VK_DOWN | VK_UP if d.what == What::Search => {}
                VK_TAB => return Ok(()),
                _ => {
                    let was = d.text.text.clone();
                    kit::edit_key(&mut d.text, k, h);
                    let changed = was != d.text.text;
                    self.typed_in(e, changed);
                    return Ok(());
                }
            }
        }
        let step = |s: Step, me: &mut Self, e: &mut Env| -> Result<()> {
            let mut p = me.picks.clone();
            p.step(s, &me.grid, shift);
            me.pick(e, p);
            me.reveal(e);
            me.look_under();
            Ok(())
        };
        let page = ((self.s.hgt - self.pads().0 - self.low()) / self.grid.cell.1).max(1.0) as i32;
        match key {
            VK_LEFT if alt => self.act(e, Do::Back),
            VK_RIGHT if alt => self.act(e, Do::Next),
            VK_UP if alt || ctrl => self.act(e, Do::Up),
            VK_RETURN if alt => self.act(e, Do::Properties),
            VK_BROWSER_BACK => self.act(e, Do::Back),
            VK_BROWSER_FORWARD => self.act(e, Do::Next),
            VK_BACK => self.act(e, Do::Up),
            VK_DOWN if ctrl => self.act(e, Do::Open),
            VK_LEFT if self.in_columns() => match self.cols.len() {
                0 => Ok(()),
                n => self.become_col(e, Which::Way(n - 1)),
            },
            VK_RIGHT if self.in_columns() => {
                if self.next_col.as_ref().is_some_and(|c| !c.items.is_empty()) {
                    self.become_col(e, Which::Next)?;
                    if self.picks.set.is_empty() {
                        self.pick(e, Picks::one(0));
                    }
                }
                Ok(())
            }
            VK_LEFT => step(Step::Left, self, e),
            VK_RIGHT => step(Step::Right, self, e),
            VK_UP => step(Step::Up, self, e),
            VK_DOWN => step(Step::Down, self, e),
            VK_HOME => step(Step::First, self, e),
            VK_END => step(Step::Last, self, e),
            VK_PRIOR => step(Step::Page(-page), self, e),
            VK_NEXT => step(Step::Page(page), self, e),
            VK_RETURN if self.ask.is_some() => self.take(e),
            VK_RETURN => self.act(e, Do::Open),
            // With a name half typed a space belongs to it.
            VK_SPACE if self.typing().is_none() => self.act(e, Do::Look),
            VK_F2 => self.act(e, Do::Rename),
            VK_F5 => {
                self.ask(e);
                Ok(())
            }
            VK_DELETE => self.act(e, if shift { Do::Erase } else { Do::Bin }),
            VK_ESCAPE if self.ask.is_some() => {
                self.leave(e);
                Ok(())
            }
            VK_TAB if self.saving() && !ctrl => {
                self.write_name(true);
                Ok(())
            }
            VK_ESCAPE => {
                if !self.cut.is_empty() {
                    self.cut.clear();
                    clipboard::clear(self.h());
                    self.scroll.spoil();
                }
                self.pick(e, Picks::default());
                Ok(())
            }
            VK_A if ctrl => self.act(e, Do::All),
            VK_C if ctrl && shift => self.act(e, Do::CopyPath),
            VK_C if ctrl => self.act(e, Do::Copy),
            VK_X if ctrl => self.act(e, Do::Cut),
            VK_V if ctrl => self.act(e, Do::Paste),
            VK_Z if ctrl => self.act(e, Do::Undo),
            VK_N if ctrl && shift => self.act(e, Do::NewFolder),
            VK_N if ctrl => {
                let d = self.dir().unwrap_or("").to_string();
                e.wishes.push(Wish::Window(d));
                Ok(())
            }
            VK_W if ctrl && shift => self.act(e, Do::Shut),
            VK_W if ctrl => self.act(e, Do::ShutTab(self.tab)),
            VK_T if ctrl => self.act(e, Do::NewTab),
            VK_TAB if ctrl => {
                let n = self.tabs.len();
                self.show_tab(e, (self.tab + if shift { n - 1 } else { 1 }) % n)
            }
            VK_F if ctrl => self.act(e, Do::Search),
            VK_1 if ctrl => self.act(e, Do::View(View::Icons)),
            VK_2 if ctrl => self.act(e, Do::View(View::List)),
            VK_3 if ctrl && self.ask.is_none() => self.act(e, Do::View(View::Columns)),
            VK_H if ctrl && shift => self.act(e, Do::Hidden),
            VK_OEM_PLUS | VK_ADD if ctrl => self.act(e, Do::Zoom(1)),
            VK_OEM_MINUS | VK_SUBTRACT if ctrl => self.act(e, Do::Zoom(-1)),
            VK_L if ctrl => {
                let mut t = TextBox::new(self.dir().unwrap_or(""));
                t.select_all();
                self.edit = Some(Edit { what: What::Path, text: t });
                self.dirty.bars = true;
                self.dirty.field = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }
    /// What has been typed towards a name, if that was just now.
    fn typing(&self) -> Option<&str> {
        self.typed.1.filter(|t| t.elapsed() < Duration::from_millis(900)).map(|_| self.typed.0.as_str())
    }
    fn char(&mut self, e: &mut Env, c: char) -> Result<()> {
        if c.is_control() || held(VK_CONTROL) != held(VK_MENU) || self.menu.is_some() {
            return Ok(());
        }
        if let Some(d) = &mut self.edit {
            d.text.insert(&c.to_string());
            self.typed_in(e, true);
            return Ok(());
        }
        let mut s = self.typing().unwrap_or("").to_string();
        if s.is_empty() && c == ' ' {
            return Ok(());
        }
        // The same letter again goes on to the next name with it.
        let again = s.chars().count() == 1 && s.starts_with(c);
        if !again {
            s.push(c);
        }
        let from = self.picks.lead.map_or(0, |l| if again || s.chars().count() == 1 { l + 1 } else { l });
        if let Some(i) = typed(&self.items, from, &s) {
            self.pick(e, Picks::one(i));
            self.reveal(e);
        }
        self.typed = (s, Some(Instant::now()));
        Ok(())
    }
    fn typed_in(&mut self, e: &mut Env, changed: bool) {
        self.dirty.field = true;
        if let Some(Edit { what: What::Search, text }) = &self.edit {
            self.dirty.bars = true;
            if changed {
                if text.text.trim().is_empty() {
                    self.found.clear();
                }
                self.arrange(e);
                let _ = self.scroll.to(0.0, None);
                self.s.timer(5, Some(260));
            }
        } else if matches!(&self.edit, Some(Edit { what: What::Name, .. })) {
            self.dirty.bars = true;
        }
    }
    /// Ask the index of Windows for more than what is in this folder.
    fn search(&mut self, e: &Env) {
        let Some(Edit { what: What::Search, text }) = &self.edit else { return };
        let q = text.text.trim().to_string();
        if q.chars().count() < 2 {
            return;
        }
        let home = folder::known(Known::Home).unwrap_or_default();
        // Inside the home folder only what is below; elsewhere the index has nothing to say about the place.
        let below = self.dir().filter(|d| d.len() > home.len() && d.to_lowercase().starts_with(&home.to_lowercase())).map(|d| format!("{}\\", d.to_lowercase()));
        let (h, t, link) = (self.h(), self.turn, e.link.clone());
        util::thread("find", move || {
            let v = rancor_platform::files::search(&q, 160).unwrap_or_default();
            let v: Vec<Item> = v
                .into_iter()
                .filter(|f| below.as_ref().is_none_or(|b| f.path.to_lowercase().starts_with(b)))
                .filter_map(|f| {
                    let mut i = folder::one(&f.path)?;
                    i.from = Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned());
                    Some(i)
                })
                .collect();
            link.send(move |a| {
                if let Some((b, e)) = a.browser(h).filter(|(b, _)| b.turn == t) {
                    if matches!(&b.edit, Some(Edit { what: What::Search, text }) if text.text.trim() == q) {
                        b.found = v;
                        b.arrange(e);
                    }
                }
            });
        });
    }

    // Carrying things.

    /// Where something let go at a point would end up, and what lights up for it.
    fn target(&self, (x, y): (f32, f32)) -> Option<(String, Option<Rect>)> {
        if let Some(s) = self.side.spots.iter().find(|s| s.r.contains(x, y)) {
            return match &s.act {
                Do::Go(Place::Dir(d)) => Some((d.clone(), Some(s.r))),
                Do::Go(Place::Bin) => Some(("bin".into(), Some(s.r))),
                Do::Go(Place::Tag(n)) => Some((format!("tag:{n}"), Some(s.r))),
                _ => None,
            };
        }
        if self.tabs.len() > 1 && x > SIDE && y < self.head() {
            // The one that is shown is where the files are already, or below the row.
            let i = (0..self.tabs.len()).find(|i| *i != self.tab && self.tab_place(*i).contains(x, y))?;
            return match &self.tabs[i].place {
                Place::Dir(d) => Some((d.clone(), Some(self.tab_place(i)))),
                _ => None,
            };
        }
        if let Some((w, i, r)) = self.other_at(x, y) {
            let c = self.col(w)?;
            return Some(match i.and_then(|i| c.items.get(i)).filter(|i| i.folder()) {
                Some(i) => (i.path.clone(), Some(r.inset(0.0, 1.0))),
                None => (c.dir.clone(), None),
            });
        }
        if let Some((cx, cy)) = self.scroll.inside(x, y) {
            if let Some(i) = self.grid.at(cx, cy).filter(|i| self.items[*i].folder()) {
                let r = self.scroll.seen(self.grid.of(i));
                return Some((self.items[i].path.clone(), Some(if self.keep.view == View::Icons { r.inset(3.0, 2.0) } else { r.inset(0.0, 1.0) })));
            }
        }
        (x > SIDE).then(|| self.dir().map(|d| (d.to_string(), None))).flatten()
    }
    fn dragged(&mut self, e: &Env, at: Option<(f32, f32)>) -> Result<()> {
        let load = drag::load();
        let to = at.and_then(|p| self.target(p)).filter(|t| {
            // Not into itself, and not to where it is already.
            t.0 == "bin"
                || t.0.starts_with("tag:")
                || !load.iter().any(|f| {
                    same(f, &t.0)
                        || t.0.to_lowercase().starts_with(&format!("{}\\", f.to_lowercase()))
                        || (drag::moves(&t.0) && Path::new(f).parent().is_some_and(|p| same(&p.to_string_lossy(), &t.0)))
                })
        });
        if let Some(t) = &to {
            drag::answer(true, t.0 == "bin" || !t.0.starts_with("tag:") && drag::moves(&t.0));
        }
        if to != self.drop_on {
            self.s.timer(3, None);
            match &to {
                Some((d, Some(r))) => {
                    self.hover.go(self.px(*r), 9.0 * self.s.scale, e.motion.follow(), Duration::from_millis(80))?;
                    if !(d == "bin" || d.starts_with("tag:")) && r.x >= SIDE {
                        self.s.timer(3, Some(1100));
                    }
                }
                _ => self.hover.hide(Duration::from_millis(100))?,
            }
            self.drop_on = to;
        }
        Ok(())
    }
    /// Take what is chosen along with the pointer, as a small pile of pictures.
    fn carry(&mut self, e: &mut Env, lead: usize) {
        let paths = self.paths();
        if paths.is_empty() {
            return;
        }
        let mut items: Vec<Item> = vec![self.items[lead].clone()];
        let first = items[0].path.clone();
        items.extend(self.chosen().into_iter().filter(|i| i.path != first).cloned());
        let image = bundle(e, self.s.scale, &items, self.thumb_px());
        e.later(move || drag::carry(&paths, image));
    }

    // Painting.

    fn thumb_px(&self) -> u32 {
        let s = if self.keep.view == View::Icons { ICONS[self.keep.zoom] } else { 22.0 };
        (s * self.s.scale).round() as u32
    }
    pub fn paint(&mut self, e: &mut Env) -> Result<()> {
        if self.tagged != e.tagged {
            self.tagged = e.tagged;
            self.dirty.side = true;
            self.scroll.spoil();
            self.spoil_cols();
            if matches!(self.place, Place::Tag(_)) {
                self.ask(e);
            }
        }
        if std::mem::take(&mut self.dirty.next) && self.in_columns() {
            self.update_next(e)?;
        }
        let info = self.dirty.info;
        let d = std::mem::take(&mut self.dirty);
        self.dirty.info = info || d.size;
        let k = self.s.scale;
        if d.size {
            let all = (self.s.w * k, self.s.hgt * k);
            self.page.SetSize(windows_numerics::Vector2 { X: all.0, Y: all.1 })?;
            for f in [&self.here, &self.hover, &self.pointed, &self.band].into_iter().chain(&self.lines) {
                f.visual.SetSize(windows_numerics::Vector2 { X: all.0, Y: all.1 })?;
            }
            self.lay_out()?;
            let v = self.area();
            let pad = self.pads();
            self.frost[0].place(self.px(rect(v.x, 0.0, v.w, pad.0)))?;
            self.frost[1].place(self.px(rect(v.x, self.s.hgt - self.low(), v.w, self.low())))?;
            self.lights.paint(&self.s, &e.pal, 24.0, 21.0, self.over_lights, self.active)?;
        }
        if d.side {
            self.paint_side(e)?;
            self.lights.paint(&self.s, &e.pal, 24.0, 21.0, self.over_lights, self.active)?;
        }
        if d.bars {
            self.paint_top(e)?;
            self.paint_foot(e)?;
        }
        if d.side || d.bars || d.size {
            self.hold();
        }
        // Pictures first, as asking for them needs what painting only reads.
        let (from, to) = self.scroll.alive();
        let px = self.thumb_px();
        let thumbs: HashMap<usize, std::rc::Rc<rancor_compose::Bitmap>> = self.grid.between(from, to).filter_map(|i| Some((i, e.thumb(self.items.get(i)?, px)?))).collect();
        let mut names = std::mem::take(&mut self.names);
        if self.keep.view == View::Icons {
            let w = self.grid.cell.0 - 8.0;
            for i in self.grid.between(from, to) {
                if let Some(it) = self.items.get(i).filter(|i| !names.contains_key(i.shown())) {
                    names.insert(it.shown().into(), two_lines(&e.gfx.shared, it.shown(), w, 400));
                }
            }
        }
        if d.field {
            self.paint_field(e)?;
        }
        let r = self.scroll.paint(|p| self.paint_items(e, p, &thumbs, &names));
        self.names = names;
        r?;
        self.paint_cols(e)
    }
    /// Tell Windows where the window can be taken hold of.
    fn hold(&self) {
        let k = self.s.scale;
        let mut h = win::Hold { bar: vec![rect(0.0, 0.0, self.s.w, TOP).scale(k)], spots: vec![], big: self.lights.r[2].scale(k) };
        h.spots.extend(self.side.spots.iter().chain(&self.top.spots).map(|s| s.r.scale(k)));
        h.spots.push(self.lights.all().inset(-4.0, -4.0).scale(k));
        if let Some(m) = &self.menu {
            // While a menu is open every click is its business.
            h.bar.clear();
            h.spots.push(m.r.scale(k));
            h.big = Rect::default();
        }
        win::hold(self.h(), h);
    }
    fn paint_side(&mut self, e: &Env) -> Result<()> {
        let c = e.pal;
        let card = rect(8.0, 8.0, SIDE - 8.0, self.s.hgt - 16.0);
        let mut rows: Vec<Side> = vec![];
        let mut heads: Vec<(Rect, &str)> = vec![];
        let mut y = card.y + 44.0;
        let row = |y: f32| rect(card.x + 8.0, y, card.w - 16.0, 28.0);
        let mut add = |y: &mut f32, glyph: char, label: String, place: Place| {
            let dot = if let Place::Tag(n) = &place { Some(rgb(TAGS[*n].1)) } else { None };
            rows.push(Side { r: row(*y), glyph, dot, label, place: Some(place) });
            *y += 29.0;
        };
        heads.push((row(y), tr("Favourites")));
        y += 26.0;
        for (gl, n, p) in &self.places {
            add(&mut y, *gl, n.clone(), p.clone());
        }
        for p in &self.keep.pins {
            add(&mut y, g::FOLDER, crumbs(p).pop().map(|c| c.0).unwrap_or_default(), Place::Dir(p.clone()));
        }
        y += 10.0;
        heads.push((row(y), tr("Locations")));
        y += 26.0;
        for d in &self.disks {
            let name = if d.label.is_empty() { tr("Local Disk").to_string() } else { d.label.clone() };
            add(&mut y, g::DISK, format!("{name} ({}:)", d.letter), Place::Dir(format!("{}:\\", d.letter)));
        }
        add(&mut y, g::DELETE, tr("Recycle Bin").into(), Place::Bin);
        // Only those in use: with none of them there is nothing to go to.
        let used = e.tags.used();
        if used != 0 || matches!(self.place, Place::Tag(_)) {
            y += 10.0;
            heads.push((row(y), tr("Tags")));
            y += 26.0;
            for (n, t) in TAGS.iter().enumerate().filter(|(n, _)| used & (1 << n) != 0 || self.place == Place::Tag(*n)) {
                add(&mut y, ' ', tr(t.0).into(), Place::Tag(n));
            }
        }
        let active = self.active;
        let at = rect(0.0, 0.0, SIDE + 2.0, self.s.hgt);
        let here = rows.iter().find(|r| match (&r.place, &self.place) {
            (Some(Place::Dir(a)), Place::Dir(b)) => same(a, b),
            (Some(a), b) => a == b,
            _ => false,
        });
        match here {
            Some(s) => self.here.go(self.px(s.r), 8.0 * self.s.scale, e.motion.follow(), Duration::from_millis(100))?,
            None => self.here.hide(Duration::from_millis(100))?,
        }
        let here = here.map(|s| s.r);
        self.side.paint(&self.s, at, |p, v| {
            let q = 14.0;
            p.fill(card, q, if c.dark { Color::WHITE.alpha(0.055) } else { Color::WHITE.alpha(0.55) });
            let w = |a: f32| Color::WHITE.alpha(if c.dark { a } else { a * 3.0 });
            p.stroke(card.inset(-0.5, -0.5), q + 0.5, 1.0, Color::BLACK.alpha(if c.dark { 0.28 } else { 0.07 }));
            p.stroke_gradient(card.inset(0.5, 0.5), q - 0.5, 1.0, &[(0.0, w(0.24)), (0.3, w(0.08)), (0.7, w(0.05)), (1.0, w(0.12))], true);
            for (r, t) in heads.into_iter().filter(|h| h.0.bottom() < card.bottom() - 4.0) {
                p.text(t, r.inset(9.0, 0.0), style(11.5, 600, c.faint, Align::Left));
            }
            for s in &rows {
                if s.r.bottom() > card.bottom() - 4.0 {
                    break;
                }
                let on = here == Some(s.r);
                match s.dot {
                    Some(d) => p.fill(rect(s.r.x + 6.0, s.r.y, 24.0, s.r.h).center(11.0, 11.0), 5.5, d),
                    None => p.icon(s.glyph, rect(s.r.x + 6.0, s.r.y, 24.0, s.r.h), 15.0, if active { c.accent } else { c.dim }),
                }
                p.text(&s.label, rect(s.r.x + 36.0, s.r.y, s.r.w - 42.0, s.r.h), style(13.0, if on { 600 } else { 400 }, c.text, Align::Left));
                if let Some(pl) = &s.place {
                    spot(v, s.r, if on { -1.0 } else { 8.0 }, Do::Go(pl.clone()));
                }
            }
        })?;
        self.rows = rows;
        Ok(())
    }
    fn paint_top(&mut self, e: &Env) -> Result<()> {
        let c = e.pal;
        let v = self.area();
        let at = rect(v.x, 0.0, v.w, self.pads().0 + 1.0);
        let head = self.head();
        let tabs: Vec<(Rect, String)> =
            if self.tabs.len() > 1 { (0..self.tabs.len()).map(|i| (self.tab_place(i), self.name_of(if i == self.tab { &self.place } else { &self.tabs[i].place }))).collect() } else { vec![] };
        let tab = self.tab;
        let title = self.title();
        let (back, next) = (!self.back.is_empty(), !self.next.is_empty());
        let (view, order, list) = (self.keep.view, self.keep.order, self.keep.view == View::List);
        let search = matches!(&self.edit, Some(Edit { what: What::Search, .. }));
        let typed = self.edit.as_ref().filter(|_| search).is_some_and(|d| !d.text.is_empty());
        let cols = columns(v);
        let (active, asking) = (self.active, self.ask.is_some());
        self.top.paint(&self.s, at, |p, s| {
            let cy = 28.0;
            let bar = |x: f32, w: f32| rect(x, cy - 16.0, w, 32.0);
            let nav = bar(v.x + 12.0, 72.0);
            capsule(p, &c, nav);
            glyph(p, &c, s, rect(nav.x, nav.y, 36.0, nav.h), g::LEFT, back, Do::Back);
            glyph(p, &c, s, rect(nav.x + 36.0, nav.y, 36.0, nav.h), g::RIGHT, next, Do::Next);
            p.fill(rect(nav.cx() - 0.5, nav.y + 9.0, 1.0, nav.h - 18.0), 0.0, c.line);
            // From the right: the search, then what changes the view.
            let wide = v.w > 620.0;
            let find = bar(v.right() - 12.0 - if wide || search { 190.0 } else { 36.0 }, if wide || search { 190.0 } else { 36.0 });
            capsule(p, &c, find);
            p.icon(g::SEARCH, rect(find.x + 4.0, find.y, 28.0, find.h), 13.0, c.dim);
            if wide && !search {
                p.text(tr("Search"), rect(find.x + 34.0, find.y, find.w - 44.0, find.h), style(13.0, 400, c.faint, Align::Left));
            }
            if typed {
                let x = rect(find.right() - 30.0, find.y + 3.0, 26.0, 26.0);
                p.icon(g::CLOSE, x, 10.0, c.dim);
                spot(s, x, 13.0, Do::NoSearch);
            } else if !search {
                spot(s, find, 16.0, Do::Search);
            }
            let more = bar(find.x - 10.0 - 72.0, 72.0);
            capsule(p, &c, more);
            glyph(p, &c, s, rect(more.x, more.y, 36.0, more.h), '\u{E8CB}', true, Do::SortMenu);
            glyph(p, &c, s, rect(more.x + 36.0, more.y, 36.0, more.h), g::MORE, true, Do::MoreMenu);
            // Without room for both, the name of the folder is worth more than what the keys do too.
            let both = v.w > 470.0;
            let ways = [('\u{F0E2}', View::Icons), ('\u{E8FD}', View::List), ('\u{E90D}', View::Columns)];
            let ways = &ways[..if asking { 2 } else { 3 }];
            let views = if both { bar(more.x - 10.0 - 36.0 * ways.len() as f32, 36.0 * ways.len() as f32) } else { bar(more.x, 0.0) };
            if both {
                capsule(p, &c, views);
            }
            for (i, (icon, w)) in ways.iter().copied().enumerate().filter(|_| both) {
                let r = rect(views.x + i as f32 * 36.0, views.y, 36.0, views.h);
                let on = view == w;
                if on {
                    p.fill(r.inset(2.5, 2.5), 13.5, if c.dark { c.raised } else { Color::BLACK.alpha(0.085) });
                }
                p.icon(icon, r, 14.0, if on { c.text } else { c.dim });
                if !on {
                    spot(s, r.inset(2.0, 2.0), 14.0, Do::View(w));
                }
            }
            p.text(&title, rect(nav.right() + 14.0, 0.0, views.x - nav.right() - 28.0, 56.0), style(15.5, 650, if active { c.text } else { c.dim }, Align::Left));
            for (i, (r, name)) in tabs.iter().enumerate() {
                let on = i == tab;
                if on {
                    p.fill(*r, 9.0, if c.dark { Color::WHITE.alpha(0.13) } else { Color::BLACK.alpha(0.075) });
                } else if i + 1 != tab && i + 1 < tabs.len() {
                    p.fill(rect(r.right() + 1.5, r.y + 7.0, 1.0, r.h - 14.0), 0.0, c.line);
                }
                p.text(name, r.inset(26.0, 0.0), style(12.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim }, Align::Center));
                // The button of one lies on it, so it is asked first.
                let x = rect(r.x + 5.0, r.cy() - 9.0, 18.0, 18.0);
                p.icon(g::CLOSE, x, 8.0, if on { c.dim } else { c.faint });
                spot(s, x, 9.0, Do::ShutTab(i));
                spot(s, *r, if on { -1.0 } else { 9.0 }, Do::Tab(i));
            }
            if let Some((r, _)) = tabs.last() {
                let x = rect(r.right() + 6.0, r.cy() - 13.0, 26.0, 26.0);
                p.icon(g::ADD, x, 12.0, c.dim);
                spot(s, x, 13.0, Do::NewTab);
            }
            if list {
                let y = head - 1.0;
                for (r, by, name) in [(cols.0, By::Name, tr("Name")), (cols.1, By::Date, tr("Date modified")), (cols.2, By::Size, tr("Size")), (cols.3, By::Kind, tr("Kind"))] {
                    if r.w <= 0.0 {
                        continue;
                    }
                    let on = order.by == by;
                    let r = rect(r.x, y, r.w, HEAD);
                    let ink = if on { c.text } else { c.dim };
                    let right = by == By::Size;
                    p.text(name, rect(r.x, r.y, r.w - if right { 0.0 } else { 16.0 }, r.h), style(11.5, if on { 600 } else { 400 }, ink, if right { Align::Right } else { Align::Left }));
                    if on {
                        let w = p.measure(name, 11.5, 600);
                        let x = if right { r.right() - w - 9.0 } else { r.x + w + 9.0 };
                        let (a, b) = if order.down { (-1.6, 1.6) } else { (1.6, -1.6) };
                        p.line((x - 3.4, r.cy() + a), (x, r.cy() + b), 1.3, ink);
                        p.line((x, r.cy() + b), (x + 3.4, r.cy() + a), 1.3, ink);
                    }
                    spot(s, rect(r.x - 8.0, r.y + 2.0, r.w + if right { 14.0 } else { 4.0 }, r.h - 4.0), 7.0, Do::Sort(by));
                }
            }
            p.fill(rect(v.x, at.h - 1.0, v.w, 1.0), 0.0, c.line);
        })
    }
    fn paint_foot(&mut self, e: &Env) -> Result<()> {
        if self.ask.is_some() {
            return self.paint_answers(e);
        }
        let c = e.pal;
        let v = self.area();
        let r = rect(v.x, self.s.hgt - FOOT, v.w, FOOT);
        let n = self.items.len() as u64;
        let things = |n| plural(n, "item", "items", ["element", "elementy", "elementów"]);
        let mut say = if self.wait { String::new() } else { things(n) };
        let chosen = self.chosen();
        if !chosen.is_empty() {
            say = if rancor_core::i18n::polish() { format!("zaznaczono {} z {n}", chosen.len()) } else { format!("{} of {n} selected", chosen.len()) };
            let size: u64 = chosen.iter().map(|i| i.size).sum();
            if size > 0 && chosen.iter().all(|i| !i.folder()) {
                say = format!("{say}, {}", bytes(size));
            }
        } else if let Some(f) = self.free {
            say = format!("{say}, {} {}", bytes(f), tr("available"));
        }
        let path = self.dir().map(crumbs).unwrap_or_default();
        self.foot.paint(&self.s, r, |p, s| {
            p.fill(rect(r.x, r.y, r.w, 1.0), 0.0, c.line);
            let w = p.measure(&say, 11.5, 400) + 4.0;
            p.text(&say, rect(r.right() - 16.0 - w, r.y, w, r.h), style(11.5, 400, c.dim, Align::Right));
            // The end of the path is what matters when there is little room.
            let room = r.w - w - 48.0;
            let widths: Vec<f32> = path.iter().map(|c| p.measure(&c.0, 11.5, 400).min(180.0) + 12.0).collect();
            let mut first = 0;
            while first + 1 < path.len() && widths[first..].iter().sum::<f32>() + (path.len() - first) as f32 * 12.0 > room {
                first += 1;
            }
            let mut x = r.x + 12.0;
            for (i, ((name, to), w)) in path.iter().zip(&widths).enumerate().skip(first) {
                let q = rect(x, r.y + 5.0, w.min(r.right() - x), r.h - 10.0);
                let last = i + 1 == path.len();
                p.text(name, q.inset(6.0, 0.0), style(11.5, 400, if last { c.text } else { c.dim }, Align::Left));
                if !last {
                    spot(s, q, 6.0, Do::Go(Place::Dir(to.clone())));
                    p.icon(g::RIGHT, rect(q.right(), r.y, 12.0, r.h), 7.0, c.faint);
                }
                x += w + 12.0;
            }
        })
    }
    fn paint_items(&self, e: &Env, p: &mut Painter, thumbs: &HashMap<usize, std::rc::Rc<rancor_compose::Bitmap>>, names: &HashMap<String, [String; 2]>) {
        let c = e.pal;
        if self.items.is_empty() {
            if self.wait {
                return;
            }
            let searching = matches!(&self.edit, Some(Edit { what: What::Search, text }) if !text.is_empty());
            let (gl, t) = match () {
                _ if self.failed => (g::LOCK, tr("This folder cannot be opened")),
                _ if searching => (g::SEARCH, tr("Nothing found")),
                _ if self.place == Place::Bin => (g::DELETE, tr("The bin is empty")),
                _ if self.ask.is_some() && !self.all.is_empty() => (g::FOLDER, tr("Nothing here that fits")),
                _ => (g::FOLDER, tr("This folder is empty")),
            };
            let y = (self.s.hgt - self.pads().0 - self.low()) / 2.0 - 50.0;
            // Only there while there is nothing else, so it may stick out of an empty content.
            p.icon(gl, rect(0.0, y, p.size.0, 34.0), 30.0, c.faint);
            p.text(t, rect(0.0, y + 42.0, p.size.0, 22.0), style(14.0, 600, c.dim, Align::Center));
            return;
        }
        let now = util::local_now();
        for (i, it) in self.items.iter().enumerate().take(self.grid.n) {
            let r = self.grid.of(i);
            if !p.sees(r) {
                continue;
            }
            let on = self.picks.has(i);
            let dull = it.hidden || self.cut.contains(&it.path);
            let k = if dull { 0.5 } else { 1.0 };
            let t = thumbs.get(&i).map(|b| &**b);
            let mark = it.folder().then(|| self.mark(&it.path)).flatten();
            let named = matches!(&self.edit, Some(Edit { what: What::Rename(x), .. }) if *x == it.path);
            let (fill, ink) = if self.active { (chosen_ink(c.accent), Color::WHITE) } else { (if c.dark { rgb(0x47474b) } else { rgb(0xd6d6da) }, c.text) };
            match self.keep.view {
                View::Icons => {
                    let s = ICONS[self.keep.zoom];
                    let pic = rect(r.cx() - s / 2.0, r.y + 8.0, s, s);
                    if on {
                        p.fill(pic.inset(-6.0, -5.0), 10.0, if c.dark { Color::WHITE.alpha(0.11) } else { Color::BLACK.alpha(0.075) });
                    }
                    draw_picture(p, it, t, pic, k, mark);
                    if named {
                        continue;
                    }
                    let Some(n) = names.get(it.shown()) else { continue };
                    let mut y = pic.bottom() + 8.0;
                    let marks = e.tags.of(&it.path);
                    for (k0, l) in n.iter().filter(|l| !l.is_empty()).enumerate() {
                        let w = p.measure(l, TEXT, 400) + 1.0;
                        if k0 == 0 && marks != 0 {
                            dots(p, &c, marks, (r.cx() - w / 2.0 - 8.0).max(r.x + 26.0), y + 9.0, true, None);
                        }
                        if on {
                            p.fill(rect(r.cx() - w / 2.0 - 6.0, y, w + 12.0, 18.0), 5.0, fill);
                        }
                        p.text(l, rect(r.cx() - w / 2.0 - 4.0, y, w + 8.0, 17.0), style(TEXT, 400, if on { ink } else { c.text.alpha(k) }, Align::Center));
                        y += 17.0;
                    }
                }
                View::Columns => self.paint_row(e, p, it, r, t, on.then_some((fill, ink)), named),
                View::List => {
                    let q = r.inset(0.0, 1.0);
                    if on {
                        // Neighbours grow together into one field.
                        let (up, down) = (i > 0 && self.picks.has(i - 1), self.picks.has(i + 1));
                        p.fill(q, 7.0, fill);
                        if up {
                            p.fill(rect(q.x, r.y - 1.0, q.w, 12.0), 0.0, fill);
                        }
                        if down {
                            p.fill(rect(q.x, r.bottom() - 11.0, q.w, 12.0), 0.0, fill);
                        }
                    } else if i % 2 == 1 {
                        p.fill(q, 7.0, if c.dark { Color::WHITE.alpha(0.026) } else { Color::BLACK.alpha(0.024) });
                    }
                    draw_picture(p, it, t, rect(r.x + 8.0, r.cy() - 11.0, 22.0, 22.0), k, None);
                    let v = self.view_rect();
                    let (a, b, d, f) = columns(rect(0.0, 0.0, v.w, v.h));
                    let at = |c: Rect| rect(c.x, r.y, c.w, r.h);
                    let (main, dim) = if on { (ink, ink.alpha(0.78)) } else { (c.text.alpha(k), c.dim.alpha(c.dim.a * k)) };
                    if !named {
                        let mut a = at(a);
                        a.w -= 12.0;
                        let wide = dots(p, &c, e.tags.of(&it.path), a.right(), a.cy(), true, on.then_some(fill));
                        a.w -= if wide > 0.0 { wide + 8.0 } else { 0.0 };
                        p.text(it.shown(), a, style(13.0, 400, main, Align::Left));
                        // Things from elsewhere say where that is.
                        if let Some(from) = it.from.as_ref().and_then(|f| crumbs(f).pop()) {
                            let w = p.measure(it.shown(), 13.0, 400) + 10.0;
                            if a.w - w > 40.0 {
                                p.text(&from.0, rect(a.x + w, a.y, a.w - w, a.h), style(11.5, 400, dim, Align::Left));
                            }
                        }
                    }
                    p.text(&when(it.modified, now, e.h24), at(b), style(12.0, 400, dim, Align::Left));
                    p.text(&if it.folder() { "—".into() } else { bytes(it.size) }, at(d), style(12.0, 400, dim, Align::Right));
                    p.text(it.kind.label(), at(f), style(12.0, 400, dim, Align::Left));
                }
            }
        }
    }
    /// The mark on the front of one of the folders everybody has.
    fn mark(&self, path: &str) -> Option<char> {
        self.places.iter().find(|p| matches!(&p.2, Place::Dir(d) if same(d, path))).map(|p| p.0)
    }
    /// The text field of now: in the search, over a name, or in place of the title.
    fn paint_field(&mut self, e: &Env) -> Result<()> {
        let c = e.pal;
        // The name under the field is not painted. Only its place has to be painted when that changes.
        let named = self.edit.as_ref().and_then(|d| if let What::Rename(p) = &d.what { Some(p.clone()) } else { None });
        if named != self.named {
            for p in [std::mem::replace(&mut self.named, named.clone()), named].into_iter().flatten() {
                self.pictured(&p);
            }
        }
        let Some(d) = &self.edit else {
            self.field.visual.SetIsVisible(false)?;
            self.caret.visual.SetIsVisible(false)?;
            self.text_at = Default::default();
            return Ok(());
        };
        let v = self.view_rect();
        let (r, size, plate) = match &d.what {
            What::Search => (rect(self.area().right() - 202.0 + 34.0, 13.0, 190.0 - 68.0, 30.0), 13.0, false),
            What::Name => (self.ask.as_ref().map(|q| q.field).unwrap_or_default(), 13.0, true),
            What::Path => (rect(self.area().x + 98.0, 13.0, (self.area().w - 98.0 - 400.0).max(180.0), 30.0), 13.0, true),
            What::Rename(p) => {
                let Some(i) = self.items.iter().position(|i| same(&i.path, p)) else { return Ok(()) };
                let q = self.scroll.seen(self.grid.of(i));
                let r = match self.keep.view {
                    View::Icons => {
                        let w = (e.gfx.shared.measure(&d.text.text, TEXT, 400, None).0 + 22.0).clamp(80.0, 240.0);
                        rect(q.cx() - w / 2.0, q.y + 8.0 + ICONS[self.keep.zoom] + 6.0, w, 22.0)
                    }
                    View::Columns => rect(q.x + 28.0, q.y + 2.0, q.w - 32.0, q.h - 4.0),
                    View::List => {
                        let a = columns(rect(0.0, 0.0, v.w, v.h)).0;
                        rect(v.x + a.x - 7.0, q.y + 2.0, a.w, q.h - 4.0)
                    }
                };
                (r, if self.keep.view == View::Icons { TEXT } else { 13.0 }, true)
            }
        };
        let text = r.inset(if plate { 7.0 } else { 0.0 }, 0.0);
        let (t, s) = (d.text.clone(), &self.s);
        let shown = !matches!(d.what, What::Rename(_)) || (r.y > self.pads().0 - 4.0 && r.bottom() < s.hgt - self.low() + 4.0);
        let mut caret = Rect::default();
        let room = 5.0;
        self.field.visual.SetOffset(Vector3 { X: ((r.x - room) * s.scale).round(), Y: ((r.y - room) * s.scale).round(), Z: 0.0 })?;
        self.field.paint(r.w + 2.0 * room, r.h + 2.0 * room, s.scale, |p| {
            p.inner(rect(room - r.x, room - r.y, s.w, s.hgt), |p| {
                if plate {
                    let q = (r.h / 2.0).min(8.0);
                    p.fill(r.inset(-3.0, -3.0), q + 3.0, c.accent.alpha(0.35));
                    p.fill(r, q, if c.dark { rgb(0x2a2a2e) } else { Color::WHITE });
                    p.stroke(r.inset(0.5, 0.5), q, 1.0, c.accent);
                }
                caret = kit::edit(p, &c, &t, text, size);
            })
        })?;
        self.field.visual.SetIsVisible(shown)?;
        self.caret.visual.SetIsVisible(shown && t.selection().0 == t.selection().1)?;
        self.caret.place(caret.scale(s.scale))?;
        crate::win::caret(s.h, (caret.x * s.scale) as i32, (caret.y * s.scale) as i32, (caret.h * s.scale) as i32);
        self.text_at = (text, size);
        Ok(())
    }
}

/// Things on their way with the pointer: a small pile of their pictures, the first on top, and how many they are.
pub fn bundle(e: &mut Env, k: f32, all: &[Item], px: u32) -> Option<drag::Image> {
    let items = &all[..all.len().min(4)];
    let n = all.len();
    let size = 72.0;
    let thumbs: Vec<_> = items.iter().map(|i| e.thumb(i, px)).collect();
    let (w, h) = (((size + 60.0) * k) as u32, ((size + 40.0) * k) as u32);
    let bgra = e.gfx.offscreen(w, h, k, |p| {
        for (n, (i, t)) in items.iter().zip(&thumbs).enumerate().rev() {
            let d = n as f32 * 7.0;
            draw_picture(p, i, t.as_deref(), rect(8.0 + d, 18.0 - d * 0.6, size, size), 0.92 - n as f32 * 0.16, None);
        }
        if n > 1 {
            let t = n.to_string();
            let w = (p.measure(&t, 12.0, 600) + 12.0).max(22.0);
            let r = rect(size - 2.0, 6.0, w, 22.0);
            p.fill(r, 11.0, rgb(0xff3b30));
            p.text(&t, r, style(12.0, 600, Color::WHITE, Align::Center));
        }
    });
    Some(drag::Image { size: (w, h), bgra: bgra.ok()?, grip: ((40.0 * k) as i32, (56.0 * k) as i32) })
}

/// What has moved from where to where, as undoing it would bring it back.
pub fn went(undo: &Option<Job>) -> Vec<(String, String)> {
    match undo {
        Some(Job::Put(v)) => v.iter().map(|(a, b)| (b.clone(), a.clone())).collect(),
        Some(Job::Rename(now, name)) => Path::new(now).parent().map(|d| (d.join(name).to_string_lossy().into_owned(), now.clone())).into_iter().collect(),
        _ => vec![],
    }
}

/// The one thing that came since it was asked for.
pub fn came((since, was): &(Instant, std::collections::HashSet<String>), now: &[Item]) -> Option<String> {
    let mut new = now.iter().filter(|i| !was.contains(&i.path));
    new.next().filter(|_| new.next().is_none() && since.elapsed() < Duration::from_secs(4)).map(|i| i.path.clone())
}

/// The marks of something as small dots, the first in front. `x` is where they begin, or end if `left`.
pub fn dots(p: &Painter, c: &Palette, tags: u8, x: f32, y: f32, left: bool, ring: Option<Color>) -> f32 {
    let v: Vec<u32> = TAGS.iter().enumerate().filter(|(i, _)| tags & (1 << i) != 0).map(|(_, t)| t.1).collect();
    if v.is_empty() {
        return 0.0;
    }
    const D: f32 = 9.0;
    let wide = D + (v.len() - 1) as f32 * 5.0;
    let x = if left { x - wide } else { x };
    for (i, col) in v.iter().enumerate().rev() {
        let r = rect(x + i as f32 * 5.0, y - D / 2.0, D, D);
        p.fill(r.inset(-1.0, -1.0), D / 2.0 + 1.0, ring.unwrap_or(if c.dark { rgb(0x232326) } else { Color::WHITE }));
        p.fill(r, D / 2.0, rgb(*col));
    }
    wide
}

/// The colour of what is chosen: deep enough for white text on it.
pub fn chosen_ink(mut c: Color) -> Color {
    while c.contrast(Color::WHITE) < 4.2 {
        c = c.mix(Color::BLACK, 0.05);
    }
    c
}

/// The columns of the list: name, date, size, kind. What has no room is left out.
fn columns(v: Rect) -> (Rect, Rect, Rect, Rect) {
    let (date, size, kind) = (if v.w > 420.0 { 150.0 } else { 0.0 }, 76.0, if v.w > 600.0 { 140.0 } else { 0.0 });
    let gap = 18.0;
    let mut x = v.right() - 24.0;
    let mut cut = |w: f32| {
        if w > 0.0 {
            x -= w;
        }
        let r = rect(x, v.y, w, v.h);
        if w > 0.0 {
            x -= gap;
        }
        r
    };
    let k = cut(kind);
    let s = cut(size);
    let d = cut(date);
    let left = v.x + 48.0;
    (rect(left, v.y, (x - left).max(40.0), v.h), d, s, k)
}

/// A file as people see it: what is in it, or a sheet, a folder, the icon of a program.
pub fn draw_picture(p: &Painter, i: &Item, t: Option<&rancor_compose::Bitmap>, r: Rect, k: f32, mark: Option<char>) {
    match (i.kind, t) {
        (Kind::Folder, _) if i.path.len() <= 3 => art::disk(p, r, k),
        (Kind::Folder, _) => art::folder(p, r, mark, k),
        (Kind::App | Kind::Link, Some(b)) => p.image_fit(b, r, k),
        (_, Some(b)) => {
            // A photo lies there like a print, with a thin edge.
            let s = (r.w / b.w as f32).min(r.h / b.h as f32);
            let a = r.center(b.w as f32 * s, b.h as f32 * s);
            let q = if r.w > 30.0 { 4.0 } else { 2.5 };
            if r.w > 30.0 {
                p.fill(a.inset(-0.5, -0.5).offset(0.0, 1.5), q + 0.5, Color::BLACK.alpha(0.20 * k));
            }
            p.image(b, a, q, k);
            p.stroke(a.inset(0.25, 0.25), q, 0.75, rgb(0x808080).alpha(0.38 * k));
        }
        _ => art::sheet(p, r, i.kind, &extension(&i.name), k),
    }
}

/// A name on two lines at most. When it is longer than that its middle is left out, as its end says what it is.
pub fn two_lines(sh: &rancor_compose::painter::Shared, name: &str, w: f32, weight: u16) -> [String; 2] {
    let wide = |s: &str| sh.measure(s, TEXT, weight, None).0;
    if wide(name) <= w {
        return [name.into(), String::new()];
    }
    let chars: Vec<char> = name.chars().collect();
    let fit = |from: usize| {
        let s: String = chars[from..].iter().collect();
        let mut n = sh.char_at(&s, TEXT, weight, w).min(chars.len() - from).max(1);
        while n > 1 && wide(&chars[from..from + n].iter().collect::<String>()) > w {
            n -= 1;
        }
        n
    };
    let n = fit(0);
    // Between words if there is a place for it not too far back.
    let at = |c: &[char]| (n * 2 / 5..n).rev().find(|i| c.contains(&chars[*i]));
    let cut = at(&[' ', '-', '_']).map(|i| i + 1).or(at(&['.'])).unwrap_or(n).max(1);
    let first: String = chars[..cut].iter().collect::<String>().trim_end().into();
    let rest: String = chars[cut..].iter().collect::<String>().trim_start().into();
    if wide(&rest) <= w {
        return [first, rest];
    }
    let r: Vec<char> = rest.chars().collect();
    let tail = r.len().min(8);
    let end: String = r[r.len() - tail..].iter().collect();
    let mut head = r.len() - tail;
    while head > 0 && wide(&format!("{}…{end}", r[..head].iter().collect::<String>())) > w {
        head -= 1;
    }
    [first, format!("{}…{end}", r[..head].iter().collect::<String>())]
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.keep.save();
    }
}
