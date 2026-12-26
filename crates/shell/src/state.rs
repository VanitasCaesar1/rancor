//! Everything the interface can show, and everything it can ask for.
use rancor_compose::Bitmap;
use rancor_core::agents::{Agent, Phase};
use rancor_core::color::{Color, Palette};
use rancor_core::config::{Agents, Config, Edge, Island, Live, Outline, Style};
use rancor_core::date::Date;
use rancor_core::edit::TextBox;
use rancor_core::feeds::{Town, Weather};
use rancor_core::ics::Event;
use rancor_core::listing::Item;
use rancor_core::lyrics::Lyrics;
use rancor_core::release::{Release, Version};
use rancor_core::stash::{Sort, Stash};
use rancor_core::store::{OwnEvent, ScreenTime, Todo};
use rancor_core::tasks::Task;
use rancor_core::usage::Plan;
use rancor_platform as os;
use rancor_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    /// The island at the top, opened: what goes on, with all that can be done about it.
    Live,
    Home,
    /// The Notification Centre, which takes the place of that in the Mac style.
    Centre,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    Emoji,
    /// Everything that runs.
    Activity,
    /// The messages of the phone.
    Messages,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// A widget on the desktop.
    Piece(rancor_core::config::Piece),
    /// The windows of one app.
    Windows(String),
    /// What is in a folder of the dock: which one, and the folder below it that is open.
    Stack(String, String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    /// The name of something in the dock, with a point towards it.
    Label(String),
    Settings(Page),
    Welcome(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    /// What goes on in the island.
    Live(Option<Live>),
    App(String),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    Power,
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(u32),
    /// What the menu bar opens: the mark, the app in front, and what can be done in most of them.
    System,
    Front,
    /// One of those for the app in front, as they are known; or one that the program has itself, by its handle and place.
    Known(usize),
    Real(isize, u32),
    /// A menu behind a line of that.
    Further(isize, u32),
    Window,
    /// The recycle bin, and the question before it is emptied.
    Bin,
    EmptyBin,
    /// Something that runs, and the question before it is made to end.
    Program(String),
    Force(String),
    /// What an app may do in the dock, the dock itself, a folder in it, a minimised window.
    Options(String),
    Dock,
    /// A widget on the desktop.
    Piece(rancor_core::config::Piece),
    Stack(String),
    Small(isize),
    /// What `State::choices` holds.
    Choices,
}
impl Menu {
    /// Does it hang from the menu bar?
    pub fn hangs(&self) -> bool {
        matches!(self, Menu::System | Menu::Front | Menu::Known(_) | Menu::Real(..) | Menu::Window)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Wifi,
    Bluetooth,
    Sound,
    Display,
    Wallpaper,
    /// What comes when nobody is there.
    Lock,
    Power,
    Storage,
    Startup,
    Opens,
    Tidy,
    Input,
    Computer,
    General,
    Look,
    Desktop,
    Tiles,
    Bar,
    Island,
    Home,
    Search,
    Alerts,
    Phone,
    Keys,
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 28] = [
        Page::Wifi,
        Page::Bluetooth,
        Page::Sound,
        Page::Display,
        Page::Wallpaper,
        Page::Lock,
        Page::Power,
        Page::Storage,
        Page::Startup,
        Page::Opens,
        Page::Tidy,
        Page::Input,
        Page::Computer,
        Page::General,
        Page::Look,
        Page::Desktop,
        Page::Tiles,
        Page::Bar,
        Page::Island,
        Page::Home,
        Page::Search,
        Page::Alerts,
        Page::Phone,
        Page::Keys,
        Page::Ai,
        Page::Feeds,
        Page::Privacy,
        Page::About,
    ];
    /// About Windows and the computer, not about the bar.
    pub fn of_windows(self) -> bool {
        (self as usize) < Page::General as usize
    }
}

/// What the space on a disk is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Apps,
    Data,
    Documents,
    Downloads,
    Pictures,
    Media,
    Rest,
}
impl Part {
    /// What to open to see it.
    pub fn folder(self) -> &'static str {
        match self {
            Part::Documents => "shell:Personal",
            Part::Downloads => "shell:Downloads",
            Part::Pictures => "shell:My Pictures",
            Part::Media => "shell:My Video",
            _ => "",
        }
    }
}

/// The rooms of the opened island.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Room {
    #[default]
    Home,
    Shelf,
    /// Files and texts for the phone.
    Phone,
    Mirror,
}
pub enum Mirror {
    /// Not on, or not yet.
    Off,
    On(Rc<os::camera::Camera>),
    None,
    Denied,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The cards with the latest of each.
    #[default]
    All,
    Stash,
    Todo,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    /// The city of the world clock.
    World,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    /// What the places of the windows are kept under.
    Layout,
    /// What the way it looks now is kept under.
    Dress,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
    Emoji,
    Activity,
    /// Among the messages of the phone, and what is to be sent.
    Talks,
    Reply,
    /// `short = long`
    Short,
    /// The one in the settings.
    Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    /// How large the icons in the dock are, and how much they grow under the pointer.
    Dock,
    Growth,
    /// How fast the pointer is, and how fast a held key repeats.
    Pointer,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    /// All windows next to each other, or those of one app.
    Overview(Option<String>),
    /// Take a picture of the screen.
    Snap(rancor_core::snap::Mode),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ChooseFilm,
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    /// End what an app has running without a window.
    StopBackground(String),
    /// Start it when the user signs in, or no longer.
    Login(String, bool),
    /// A click on a folder or file in the dock.
    Stack(String),
    EndProcess(u32),
    Window(isize),
    CloseWindow(isize),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    /// This one first in the island; or not there until it is over.
    Front(Live),
    Hush(Live),
    Room(Room),
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    /// Type this one, or show another kind of them.
    Emoji(u16),
    EmojiGroup(rancor_core::emoji::Group),
    /// In the activity monitor: only those with windows, in what order, one of them, end it.
    Programs(bool),
    Order(By),
    PickProgram(String),
    QuitProgram(String),
    ForceQuit(String),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    /// Dismiss all of one program; spread them out, or lay them on each other again.
    NotesOf(String),
    Spread(String),
    /// Put the widgets in order, or be done with it.
    Arranging,
    NotesClear,
    CopyCode,
    Phone(crate::phone::Dial),
    Share(crate::share::Hand),
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    /// Offer these in a menu: the name, whether it is the one, what it does.
    Choose(Rc<Vec<(String, bool, Act)>>),
    /// To the page of the settings before or after this one.
    Leaf(bool),
    Result(usize),
    Session(Session),
    Wifi(bool),
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    /// Press keys in the window that is in front.
    Press(&'static str),
    /// Choose a line in a menu of the program itself.
    Command(isize, u32),
    /// Another menu next to the line.
    Sub(Menu),
    /// Move that window.
    Arrange(os::wins::Spot),
    /// All windows of a kept arrangement to their places, or forget it.
    Layout(usize),
    LayoutForget(usize),
    /// Look like that kept theme, or forget it; the simple one is only light or dark.
    Wear(Option<usize>, bool),
    DressForget(usize),
    /// Show the lock screen, without locking.
    TryLock,
    /// Put away all windows of an app, or those of all others.
    Hide(String),
    HideOthers(String),
    EmptyBin,
    /// Change something in Windows.
    System(os::system::Do),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    ClaudeSetup,
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    Quit,
    RestartExplorer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// The phone rings, or somebody talks on it.
    Call,
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    /// Headphones that have just connected.
    Phones,
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    Next(usize),
    /// Files on their way here.
    Loads,
    /// Something that has just happened.
    Flash,
    Idle,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Flash {
    /// The charger went in or out, or the battery is nearly empty.
    Power,
    Caps(bool),
    /// A download that is complete.
    Loaded(String),
    /// Who has begun to listen, or to look.
    Using(String, bool),
    /// The phone is here, or its battery is nearly empty.
    Phone(Option<u8>),
    /// A call was taken: it goes on over there.
    Taken,
    /// A text from the phone, on the clipboard by now.
    Written(String),
}
/// A file on its way here.
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    /// As it is called now, and as it will be.
    pub part: String,
    pub path: String,
    pub size: u64,
    pub speed: f64,
    pub grew: Instant,
}
impl Load {
    /// What to call it. Some browsers do not say before it is complete.
    pub fn name(&self) -> &str {
        let n = self.path.rsplit('\\').next().unwrap_or("");
        if n.starts_with("Unconfirmed ") {
            rancor_core::i18n::tr("Download")
        } else {
            n
        }
    }
}

/// The list under Win+.
#[derive(Default)]
pub struct Activity {
    pub all: Vec<os::procs::Program>,
    pub list: Vec<Line>,
    pub by: By,
    /// Only those with windows.
    pub apps: bool,
    pub chosen: Option<String>,
}
/// One program in the list.
#[derive(Clone)]
pub struct Line {
    pub p: os::procs::Program,
    pub name: String,
    pub icon: IconRef,
    pub windows: Vec<isize>,
    /// It is Rancor itself, or a part of Windows: not to be ended here.
    pub stays: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    Name,
    #[default]
    Cpu,
    Memory,
    Disk,
}

#[derive(Default)]
pub struct Emoji {
    pub list: Vec<u16>,
    pub group: rancor_core::emoji::Group,
    /// The last one used comes first.
    pub recent: Vec<String>,
}
pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    /// The minimised windows with a place of their own in the dock, and how wide each is for its height.
    pub small: Vec<isize>,
    pub shapes: HashMap<isize, f32>,
    /// Apps used lately, the last one first.
    pub lately: Vec<String>,
    pub emoji: Emoji,
    pub activity: Activity,
    /// Places of windows, kept under names.
    pub layouts: Vec<rancor_core::tiling::Arrangement>,
    /// Apps that run without a window, and their processes.
    pub background: HashMap<String, Vec<u32>>,
    /// What is in folders that the dock shows. Nothing for one that is gone, or a file.
    pub shelves: HashMap<String, Option<Vec<Item>>>,
    /// The Alt key was down when the menu was opened: it offers more.
    pub more: bool,
    /// Whether the app whose menu is open starts with Windows.
    pub at_login: bool,
    /// What is being dragged out of the dock takes no room there.
    pub lifted: Option<String>,
    /// The folder of the dock that is open, and those whose papers look out as they are pointed at.
    pub unfolded: Option<String>,
    pub peek: Vec<(String, rancor_motion::Animated)>,
    /// Something is about to be put in front of this app or folder in the dock.
    pub gap: Option<rancor_core::dock::Thing>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them: the id and the program.
    pub shortcuts: Vec<(String, String)>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    /// The words of songs that were played, by `State::song`.
    pub lyrics: HashMap<String, Option<Lyrics>>,
    /// The name of what connected, how full its battery is, and until when to say so.
    pub phones: Option<(String, Option<u8>, Instant)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    /// What the glass is made of just now, never `Auto`.
    pub glass: rancor_core::config::Glass,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub phone: crate::phone::Mobile,
    pub shared: crate::share::Shared,
    /// What is held over the island is over the part for the phone.
    pub to_phone: bool,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    pub flash: Option<(Flash, Instant)>,
    pub loads: Vec<Load>,
    /// Until when the island says which song this is.
    pub named: Option<Instant>,
    /// What the user wants to see first in the island, and what not at all until it is over.
    pub first: Option<Live>,
    pub hushed: Vec<Live>,
    /// Files are held over it.
    pub offered: bool,
    /// What the opened island shows.
    pub room: Room,
    pub mirror: Mirror,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    pub claude_ready: bool,
    pub autostart: bool,
    pub bin_full: bool,

    // For the pages about Windows.
    pub sys: os::system::System,
    pub drives: Vec<os::stats::Disk>,
    pub parts: Vec<(Part, u64)>,
    pub weighing: bool,
    /// What the open menu offers.
    pub choices: Rc<Vec<(String, bool, Act)>>,
    /// Programs whose notifications are spread out, and whether the widgets are being put in order.
    pub spread: std::collections::HashSet<String>,
    pub arranging: bool,
    /// The menus of the window in front, if others can read them: their names, and what is behind them.
    pub titles: Vec<(String, isize)>,
    /// The menu that is open, and what came out of it: what they belong to stays lit.
    pub lit: (Option<Menu>, Option<Menu>),
    /// What is in those that were opened.
    pub lines: HashMap<isize, Vec<Option<(usize, rancor_core::menubar::Line)>>>,
    /// The pages of the settings one after another, and which of them is open.
    pub trail: (Vec<Page>, usize),
    /// The slider under the finger.
    pub sliding: Option<Slide>,
    /// The screen that shows something new on trial.
    pub testing: Option<String>,
}

impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = rancor_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            small: vec![],
            shapes: Default::default(),
            lately: vec![],
            emoji: Emoji::default(),
            activity: Activity::default(),
            layouts: vec![],
            background: Default::default(),
            shelves: Default::default(),
            more: false,
            at_login: false,
            lifted: None,
            gap: None,
            unfolded: None,
            peek: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            net: Default::default(),
            battery: None,
            glass: rancor_core::config::Glass::Live,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            phone: Default::default(),
            shared: Default::default(),
            to_phone: false,
            notes_denied: false,
            toast: None,
            code: None,
            shot: None,
            volume_until: None,
            flash: None,
            loads: vec![],
            named: None,
            first: None,
            hushed: vec![],
            offered: false,
            room: Room::Home,
            mirror: Mirror::Off,
            lyrics: Default::default(),
            phones: None,
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            tab: Tab::All,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            claude_ready: false,
            autostart: false,
            bin_full: false,
            sys: Default::default(),
            drives: vec![],
            parts: vec![],
            weighing: false,
            choices: Default::default(),
            spread: Default::default(),
            arranging: false,
            titles: vec![],
            lit: (None, None),
            lines: HashMap::new(),
            trail: Default::default(),
            sliding: None,
            testing: None,
        }
    }
    /// A menu bar and a dock instead of the row of islands?
    pub fn mac(&self) -> bool {
        self.cfg.bar.style == Style::Mac
    }
    /// Is there an island in the middle of the menu bar, instead of a part of it that comes and goes?
    pub fn island(&self) -> bool {
        self.mac() && self.cfg.island.on
    }
    /// Is it part of the edge of the screen?
    pub fn notch(&self) -> bool {
        self.island() && self.cfg.island.shape == Outline::Notch
    }
    /// Does this hang from the edge?
    pub fn hangs(&self, w: &What) -> bool {
        self.notch() && matches!(w, What::Island(Island::Pill) | What::Live | What::Code | What::Shot)
    }
    /// What is black there, whatever the rest looks like: the island, and what it turns into.
    pub fn inky(&self, w: &What) -> bool {
        self.island() && (self.cfg.island.ink || self.notch()) && matches!(w, What::Island(Island::Pill | Island::Second) | What::Live | What::Code | What::Shot)
    }
    /// The colours for something.
    pub fn pal_of(&self, w: &What) -> Palette {
        if !self.inky(w) {
            return self.pal;
        }
        let p = Palette::new(true, self.accent_of(), self.cfg.look.tint);
        let w = |a| Color::WHITE.alpha(a);
        Palette { text: Color::WHITE, dim: w(0.62), faint: w(0.4), card: w(0.1), track: w(0.18), well: w(0.09), glow: w(0.1), line: w(0.12), ..p }
    }
    /// The accent before it was made darker for light glass.
    fn accent_of(&self) -> Color {
        Color::parse(&self.cfg.look.accent).unwrap_or(self.accent)
    }
    /// The edge of the screen a part of the bar is at.
    pub fn edge(&self, i: Island) -> Edge {
        match (self.mac(), i) {
            (true, Island::Apps) => self.cfg.bar.side,
            (true, _) => Edge::Top,
            _ => self.cfg.bar.edge,
        }
    }
    /// Where a folder of the dock is.
    pub fn folder(&self, path: &str) -> String {
        if path == rancor_core::config::DOWNLOADS {
            os::folder::known(os::folder::Known::Downloads).unwrap_or_default()
        } else {
            path.into()
        }
    }
    pub fn stack(&self, path: &str) -> Option<&rancor_core::config::Stack> {
        self.cfg.bar.stacks.iter().find(|s| s.path == path)
    }
    /// The app in front; `None` when that is the desktop.
    pub fn front(&self) -> Option<&str> {
        self.owner.get(&self.active).map(|s| s.as_str())
    }
    /// The menus for the app in front, for one whose own cannot be read.
    pub fn known_menus(&self) -> Vec<&'static rancor_core::menubar::Page> {
        let Some(id) = self.front() else { return vec![] };
        rancor_core::menubar::of(id, self.app(id).map_or("", |a| &a.target))
    }
    /// How many notifications of an app are waiting.
    pub fn badge(&self, id: &str) -> u32 {
        self.notes.iter().filter(|n| self.sender(n) == id).count() as u32
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use rancor_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        rancor_core::date::clock(minutes, self.h24())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Does the music come from the phone?
    pub fn on_phone(&self) -> bool {
        self.track.as_ref().is_some_and(|t| t.app.starts_with(crate::phone::APP))
    }
    /// What tells this song from others.
    pub fn song(&self) -> Option<String> {
        self.track.as_ref().filter(|t| t.duration > 0.0).map(|t| format!("{}\n{}\n{}", t.title, t.artist, t.duration.round()))
    }
    fn words(&self) -> Option<(&Lyrics, f64)> {
        let t = self.track.as_ref().filter(|t| t.playing && self.cfg.home.lyrics)?;
        // Said a little early, the words are read when they are sung.
        Some((self.lyrics.get(&self.song()?)?.as_ref()?, t.now() + 0.25))
    }
    /// What is being sung.
    pub fn line(&self) -> Option<&str> {
        self.words().and_then(|(l, t)| l.at(t))
    }
    /// In how many milliseconds something else is.
    pub fn next_line(&self) -> Option<u64> {
        self.words().and_then(|(l, t)| Some(((l.next(t)? - t) * 1000.0) as u64 + 15))
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.phone.call.is_some() {
            Pill::Call
        } else if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if self.phones.as_ref().is_some_and(|p| p.2 > now) {
            Pill::Phones
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.flash.as_ref().is_some_and(|f| f.1 > now) {
            Pill::Flash
        } else {
            self.going().first().map_or(Pill::Idle, |l| self.pill_of(*l))
        }
    }
    fn pill_of(&self, l: Live) -> Pill {
        match l {
            Live::Music => Pill::Media,
            Live::Timer => Pill::Timer,
            Live::Downloads => Pill::Loads,
            Live::Agents => Pill::Agents,
            Live::Events => self.next_event().map_or(Pill::Idle, Pill::Next),
            _ => Pill::Idle,
        }
    }
    /// Does this go on right now, whether or not anyone wants to see it?
    pub fn lasts(&self, l: Live) -> bool {
        match l {
            // What was paused is forgotten after a while, but only where it would stay forever.
            Live::Music => self.track.as_ref().is_some_and(|t| t.playing || !self.island() || t.at.elapsed() < Duration::from_secs(600)),
            Live::Timer => self.timer.is_some(),
            Live::Downloads => !self.loads.is_empty(),
            Live::Events => self.next_event().is_some(),
            Live::Agents => !self.busy_agents().is_empty(),
            _ => false,
        }
    }
    /// What goes on, the most important first.
    pub fn going(&self) -> Vec<Live> {
        let playing = self.track.as_ref().is_some_and(|t| t.playing);
        let waits = self.agents.iter().flatten().any(|a| a.phase.waits());
        let rank = |l: &Live| match l {
            Live::Agents if waits => 0,
            Live::Timer => 1,
            Live::Music if playing => 2,
            Live::Events => 3,
            Live::Downloads => 4,
            Live::Agents => 5,
            _ => 6,
        };
        let shown = |l: &Live| self.lasts(*l) && !(self.island() && (self.cfg.island.off.contains(l) || self.hushed.contains(l)));
        let mut v: Vec<Live> = Live::ALL.into_iter().filter(shown).collect();
        v.sort_by_key(|l| (self.island() && self.first != Some(*l), rank(l)));
        v
    }
    /// What the small island next to the other one shows.
    pub fn second(&self) -> Option<Live> {
        let news = !matches!(self.pill(), Pill::Timer | Pill::Media | Pill::Next(_) | Pill::Loads | Pill::Agents);
        self.going().get(1).copied().filter(|_| self.island() && self.cfg.island.second && !news)
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event starting within the hour.
    pub fn next_event(&self) -> Option<usize> {
        self.events.iter().position(|e| !e.all_day && e.start >= self.now - 300 && e.start <= self.now + 3600)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
}
