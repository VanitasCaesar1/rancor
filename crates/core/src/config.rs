//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::{Color, TINT};
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top, Left, Right });
impl Edge {
    /// Does what is at this edge run down the screen?
    pub fn upright(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}
choice!(
    /// How a folder in the dock shows what is in it. `Auto` goes by how much that is.
    Spread { Auto, Fan, Grid, List }
);
choice!(
    /// What comes first in it.
    Rank { Added, Name, Modified, Kind }
);
choice!(
    /// One row of islands with the pill in the middle, or a menu bar along the top and a dock at the bottom.
    Style { Pill, Mac }
);
choice!(
    /// What happens when the pointer goes into a corner of the screen.
    Corner { Off, Windows, Desktop, Search, Home, Quick, Lock }
);
choice!(
    /// What the icons in the dock look like: as they are, or as clear glass.
    Icons { Colour, Clear }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the glass is made of: everything behind it, blurred as it moves; a blurred picture of the
    /// wallpaper, which costs next to nothing; or one colour. `Auto` goes by what the computer can do.
    Glass { Auto, Live, Wallpaper, Solid }
);
impl Glass {
    /// `modest`: the graphics are not made for blurring all the time, or the battery is to last.
    pub fn settled(self, modest: bool) -> Glass {
        match self {
            Glass::Auto if modest => Glass::Wallpaper,
            Glass::Auto => Glass::Live,
            g => g,
        }
    }
}
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Pl });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    /// What time it is somewhere else.
    World,
    /// The menu bar behind all of them. Only the `Mac` style has it, and it is never a part of the order.
    Menu,
    /// The small round one next to the island at the top, for a second thing that goes on. Never a part of it either.
    Second,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::World,
        Island::Menu,
        Island::Second,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status | Island::Menu | Island::Second)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub island: Isle,
    pub home: Home,
    pub centre: Centre,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub phone: Mobile,
    pub share: Share,
    pub games: Games,
    pub tiles: Tiles,
    pub desktop: Desktop,
    pub lock: Lock,
    pub themes: Themes,
    pub input: Input,
    pub feeds: Feeds,
    pub ai: Ai,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    /// Win+Tab shows all windows next to each other.
    pub overview: bool,
    /// Win+Shift+S and Print Screen take pictures of the screen with our own tool.
    pub shots: bool,
    /// They are kept in Pictures \u{203a} Screenshots, not only among what was copied.
    pub shots_folder: bool,
    pub media_keys: bool,
    /// Folders open in Files instead of Explorer, when it is we who open them.
    pub files: bool,
    /// The same, whoever opens them.
    pub folders: bool,
    /// Ctrl+Shift+Esc opens our activity monitor.
    pub activity_key: bool,
    /// When a program asks for a file, Files comes instead of the window of Windows.
    pub pickers: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.1 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

/// How large the icons in the dock can be, and how much the one under the pointer can grow.
pub const ICON: (f32, f32) = (28.0, 96.0);
pub const GROWTH: (f32, f32) = (1.1, 2.0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub style: Style,
    pub edge: Edge,
    pub order: Vec<Island>,
    pub all_screens: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    pub magnify: bool,
    pub labels: bool,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// How large the icons in the dock are, and what they look like.
    pub size: f32,
    /// How much larger the one under the pointer gets.
    pub growth: f32,
    pub look: Icons,
    /// The folders and the recycle bin at the end of the dock.
    pub places: bool,
    /// Which edge the dock is at; never the top.
    pub side: Edge,
    /// Minimised windows go into the icon of their app instead of having a picture of their own.
    pub minimise: bool,
    /// Apps used lately stay in the dock for a while.
    pub recents: bool,
    /// A dot under what is open.
    pub dots: bool,
    /// Icons hop while their app starts.
    pub hops: bool,
    pub stacks: Vec<Stack>,
    /// Upper left, upper right, lower left, lower right.
    pub corners: [Corner; 4],
}

/// A folder or a file in the dock.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stack {
    /// `shell:Downloads` is the folder for downloads, wherever that is.
    pub path: String,
    pub view: Spread,
    pub sort: Rank,
    /// The things in it lie on top of each other, instead of a folder.
    pub pile: bool,
}
pub const DOWNLOADS: &str = "shell:Downloads";

/// Something that goes on for a while and shows itself in the island.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Live {
    Music,
    Timer,
    Downloads,
    Events,
    Agents,
    /// Only for a moment: the charger, an empty battery, Caps Lock, who listens and looks.
    Power,
    Caps,
    Privacy,
}
impl Live {
    pub const ALL: [Live; 8] = [Live::Music, Live::Timer, Live::Downloads, Live::Events, Live::Agents, Live::Power, Live::Caps, Live::Privacy];
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outline {
    /// Part of the edge of the screen, as on a MacBook. Always black.
    #[default]
    Notch,
    /// Floating a little below it, as on a phone.
    Pill,
}
/// The island in the middle of the menu bar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Isle {
    pub on: bool,
    pub shape: Outline,
    /// Black, or of the same glass as everything else.
    pub ink: bool,
    /// It stays when nothing goes on.
    pub rest: bool,
    /// It opens when it is pointed at, not only when it is clicked.
    pub peek: bool,
    /// A second thing that goes on gets a small island of its own.
    pub second: bool,
    /// The title of a song stays, instead of coming up for a moment when it begins.
    pub words: bool,
    /// What it does not show.
    pub off: Vec<Live>,
}
impl Default for Isle {
    fn default() -> Self {
        Self { on: true, shape: Outline::Notch, ink: true, rest: true, peek: true, second: true, words: false, off: vec![] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
    /// Show what is being sung. For that the title of the song goes to LRCLIB.
    pub lyrics: bool,
}

/// A widget of the Notification Centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Piece {
    Music,
    Calendar,
    Weather,
    Batteries,
    /// What time it is somewhere else.
    World,
    /// How long which app was used.
    Screen,
    Todo,
    Copied,
    Timer,
}
impl Piece {
    pub const ALL: [Piece; 9] = [Piece::Music, Piece::Calendar, Piece::Weather, Piece::Batteries, Piece::World, Piece::Screen, Piece::Todo, Piece::Copied, Piece::Timer];
}
/// The Notification Centre of the Mac style: its widgets, from the top.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Centre {
    pub widgets: Vec<Piece>,
}
impl Default for Centre {
    fn default() -> Self {
        Self { widgets: Piece::ALL.to_vec() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    /// Say how full the battery of headphones is when they connect.
    pub headphones: bool,
    pub muted: Vec<String>,
}

/// An iPhone next to the computer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mobile {
    pub on: bool,
    /// Which one, by its Bluetooth address; empty: the one that is paired.
    pub address: String,
    pub notes: bool,
    pub calls: bool,
    pub music: bool,
    pub battery: bool,
    pub messages: bool,
    /// Pictures of apps and songs from Apple's directory, which learns their names.
    pub pictures: bool,
}
impl Default for Mobile {
    fn default() -> Self {
        Self { on: false, address: String::new(), notes: true, calls: true, music: true, battery: true, messages: true, pictures: true }
    }
}

/// A page for the phone in the net at home, for files and texts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Share {
    pub on: bool,
    /// The secret in its address.
    pub key: String,
}

/// What fingers, the wheel and keys do everywhere.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Input {
    /// Three fingers on the touchpad.
    pub gestures: bool,
    /// To the sides: from desktop to desktop, or from app to app.
    pub sides: Sides,
    /// The wheel of a mouse moves things evenly instead of in steps.
    pub smooth: bool,
    /// Alt does what the command key does on a Mac.
    pub mac_keys: bool,
    /// Win+. opens our emoji.
    pub emoji: bool,
    /// Short words and what they turn into.
    pub shorts: Vec<(String, String)>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sides {
    #[default]
    Desktops,
    Apps,
}
impl Default for Input {
    fn default() -> Self {
        Self { gestures: true, sides: Sides::Desktops, smooth: false, mac_keys: false, emoji: true, shorts: vec![] }
    }
}

/// The windows of other programs: where they go, and what is around them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tiles {
    /// Pulled to an edge of the screen they fill that part of it.
    pub edges: bool,
    /// Win and an arrow key.
    pub keys: bool,
    pub gap: u8,
    /// A line in the accent colour around the window in front.
    pub border: bool,
    pub corners: Corners,
    /// Title bars in the colour of the panels.
    pub titles: bool,
    /// Red, yellow and green over the buttons of the window in front.
    pub lights: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Corners {
    /// Like Windows does it.
    #[default]
    Auto,
    Round,
    Small,
    Square,
}
impl Default for Tiles {
    fn default() -> Self {
        Self { edges: true, keys: true, gap: 8, border: false, corners: Corners::Auto, titles: false, lights: false }
    }
}

/// A widget on the desktop, and where: how much of the free space is left of it and above it. Without that it finds a place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Put {
    pub piece: Piece,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<(f32, f32)>,
}

/// Our own icons on the desktop, in place of those of Windows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desktop {
    pub on: bool,
    /// The first column is at the right side.
    pub right: bool,
    pub size: u8,
    /// What is of a kind lies together.
    pub stacks: bool,
    /// A film as the picture of the desktop.
    pub live: String,
    /// It also moves while the computer runs on its battery.
    pub live_on_battery: bool,
    /// With or without the icons.
    pub widgets: Vec<Put>,
}
impl Default for Desktop {
    fn default() -> Self {
        Self { on: false, right: true, size: 64, stacks: false, live: String::new(), live_on_battery: false, widgets: vec![] }
    }
}

/// What comes when nobody is there, before Windows asks for the PIN.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lock {
    pub on: bool,
    /// After so many minutes.
    pub after: u8,
    pub music: bool,
    pub agenda: bool,
    pub weather: bool,
    /// The sign-in screen of Windows has the picture of the desktop.
    pub picture: bool,
}
impl Default for Lock {
    fn default() -> Self {
        Self { on: false, after: 5, music: true, agenda: true, weather: true, picture: false }
    }
}

/// Everything about how the computer looks and sounds, under a name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dress {
    pub name: String,
    pub dark: bool,
    pub wallpaper: String,
    pub accent: String,
    /// Sets of Windows. Empty: whatever there is.
    pub pointer: String,
    pub sounds: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Themes {
    pub kept: Vec<Dress>,
    /// Between sunrise and sunset the one, then the other.
    pub sun: bool,
    /// Names of kept ones. Empty: only light or dark.
    pub day: String,
    pub night: String,
    /// Which of the two it changed to last, so that a choice in between stays.
    pub worn: String,
}
impl Themes {
    pub fn at(&self, day: bool) -> Dress {
        let name = if day { &self.day } else { &self.night };
        self.kept.iter().find(|d| !name.is_empty() && d.name == *name).cloned().unwrap_or(Dress { dark: !day, ..Default::default() })
    }
}

/// What the process with the desktop is told.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    #[serde(flatten)]
    pub look: Desktop,
    /// Where widgets lie, in pixels of its window.
    #[serde(default)]
    pub busy: Vec<[i32; 4]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
    /// The time zone of the world clock, like `Europe/London`; empty for none.
    pub world: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            overview: true,
            shots: true,
            shots_folder: true,
            media_keys: true,
            files: true,
            folders: false,
            activity_key: false,
            pickers: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Auto,
            tint: 0.42,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            style: Style::Pill,
            edge: Edge::Top,
            order: vec![Memory, Cpu, Ai, Status, Pill, Apps, Wallpaper],
            all_screens: true,
            hide: Hide::Never,
            reserve_space: true,
            magnify: true,
            labels: true,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            size: 50.0,
            growth: 1.3,
            look: Icons::Colour,
            places: true,
            side: Edge::Bottom,
            minimise: false,
            recents: true,
            dots: true,
            hops: true,
            stacks: vec![Stack { path: DOWNLOADS.into(), ..Default::default() }],
            corners: [Corner::Off; 4],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25, lyrics: false }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, headphones: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true, world: String::new() }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Numbers, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            island: section(&t, "island"),
            home: section(&t, "home"),
            centre: section(&t, "centre"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            phone: section(&t, "phone"),
            share: section(&t, "share"),
            games: section(&t, "games"),
            tiles: section(&t, "tiles"),
            desktop: section(&t, "desktop"),
            lock: section(&t, "lock"),
            themes: section(&t, "themes"),
            input: section(&t, "input"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
        };
        c.repair();
        c
    }
    pub fn repair(&mut self) {
        let within = |v: f32, r: (f32, f32), or: f32| if v.is_finite() { v.clamp(r.0, r.1) } else { or };
        self.bar.size = within(self.bar.size, ICON, 50.0);
        self.bar.growth = within(self.bar.growth, GROWTH, 1.3);
        if self.bar.edge.upright() {
            self.bar.edge = Edge::Bottom;
        }
        if self.bar.side == Edge::Top {
            self.bar.side = Edge::Bottom;
        }
        let mut once = vec![];
        self.centre.widgets.retain(|w| {
            !once.contains(w) && {
                once.push(*w);
                true
            }
        });
        let mut paths = std::collections::HashSet::new();
        self.bar.stacks.retain(|s| !s.path.is_empty() && paths.insert(s.path.to_lowercase()));
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| !matches!(i, Island::Menu | Island::Second) && seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(TINT.0, TINT.1) } else { Look::default().tint };
        if !self.look.accent.is_empty() && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.tiles.gap = self.tiles.gap.min(24);
        self.desktop.size = self.desktop.size.clamp(40, 128);
        let mut there = vec![];
        self.desktop.widgets.retain(|w| !there.contains(&w.piece) && (there.push(w.piece), true).1);
        for w in &mut self.desktop.widgets {
            w.at = w.at.filter(|(x, y)| x.is_finite() && y.is_finite()).map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        c.desktop.widgets = vec![Put { piece: Piece::Weather, at: Some((0.25, 0.5)) }, Put { piece: Piece::Todo, at: None }];
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.42, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("rancor-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
    }
}
