//! Draws any view into a file, without touching the screen: `rancor --render home out.png`.
//! Used to look at the interface while working on it, and for the pictures in the docs.
use crate::state::*;
use crate::ui::*;
use crate::{layout, views};
use rancor_compose::{Bitmap, Coat, Gfx, Painter};
use rancor_core::agents::{Agent, Phase};
use rancor_core::color::{rgb, Color, Palette};
use rancor_core::config::{Agents, Config, Edge, Icons, Island, Live, Spread};
use rancor_core::date::Date;
use rancor_core::edit::TextBox;
use rancor_core::feeds::{Sky, Town, Weather};
use rancor_core::i18n::tr;
use rancor_core::ics::Event;
use rancor_core::release::{Note, Release, Version};
use rancor_core::removal::{Entry, Remove};
use rancor_core::stash::{Picture, Sort, StashKind};
use rancor_core::store::{OwnEvent, Todo};
use rancor_core::tasks::Task;
use rancor_core::usage::{Plan, Window};
use rancor_core::{rect, Rect};
use rancor_platform as os;
use rancor_platform::image::Pixels;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;

/// `what out.png [light] [pl] [scale=1.5] [wall=picture.jpg] [accent=#rrggbb]`; with an accent the
/// picture is used as it is, so that several views can be put back into one scene.
pub fn run(args: &[String]) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        rancor_core::i18n::set_polish(has("pl"));
        let gfx = Gfx::new()?;
        let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let mut st = demo(!has("light"), val("wall"), val("accent").and_then(Color::parse));
        let name = args.first().map_or("bar", |s| s.as_str());
        if name == "files-icon" {
            // One picture for each size, to be put into `res/files.ico`.
            for px in [16u32, 20, 24, 32, 40, 48, 64, 128, 256] {
                let bgra = gfx.offscreen(px, px, 1.0, |p| crate::files::icon(p, rect(0.0, 0.0, px as f32, px as f32)))?;
                let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
                os::image::save_png(&dir.join(format!("{px}.png")), &Pixels { w: px, h: px, bgra })?;
            }
            return Ok(());
        }
        if name == "lock" {
            let wall = val("wall").and_then(|f| os::image::load(f, 4096).ok()).map_or_else(|| os::image::decode(include_bytes!("../art/world.jpg"), 0), Ok)?;
            let (h, w) = (wall.w * 10 / 16, wall.w);
            let wall = wall.cut(rect(0.0, (wall.h as f32 - h as f32).max(0.0) / 2.0, w as f32, h.min(wall.h) as f32));
            let song = st.track.clone().map(|t| os::media::Track { cover: st.cover.as_ref().map(|c| c.0.clone()), ..t });
            let p = crate::saver::picture(&gfx, &wall, song)?;
            return os::image::save_png(std::path::Path::new(args.get(1).map_or("lock.png", |s| s.as_str())), &p);
        }
        if name == "layers" {
            let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
            let names: Vec<_> = args[2.min(args.len())..].iter().filter(|a| *a != "light" && *a != "pl" && !a.contains('=')).collect();
            // Sharp enough to be seen from up close.
            crate::icons::SIZE.store(256, std::sync::atomic::Ordering::Relaxed);
            let picture = |f: &str| val(f).and_then(|p| os::image::load(p, 512).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            let mut icons = picture("icon").map(|p| ("Notes".to_string(), Some(p))).into_iter().collect::<std::collections::HashMap<_, _>>();
            icons.insert(format!("{}{}", crate::icons::FACE, val("face").unwrap_or("")), picture("face"));
            let staged = || {
                let mut st = demo(!has("light"), None, val("accent").and_then(Color::parse));
                st.notes[0].face = val("face").map(|f| rancor_core::toast::Face { path: f.into(), round: true });
                if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
                    let tint = rancor_core::color::accent(&p.rgba());
                    st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
                }
                st
            };
            return layers(&gfx, staged, icons, &dir, &names, scale);
        }
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            std::process::exit(2);
        };
        // What glass shows of the picture on a whole screen.
        let soft = val("wall").filter(|_| name.starts_with("desk")).and_then(|f| os::image::load(f, 4096).ok()).map(|mut p| {
            p.blur(p.w as usize / 60);
            p
        });
        let out = args.get(1).cloned().unwrap_or("out.png".into());
        // The first pass finds out which pictures are needed.
        for _ in 0..2 {
            let (w, h, px) = paint(&gfx, &st, &list, scale, name.starts_with("desk").then_some(soft.as_ref()))?;
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                let made = || if name.starts_with("desk") { made_up(&gfx, &st, &k) } else { None };
                let i = made().or_else(|| crate::icons::load(&k)).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
            os::image::save_png(std::path::Path::new(&out), &Pixels { w, h, bgra: px })?;
        }
        Ok(())
    }
}

fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    let page = |s: &str| Page::ALL.into_iter().find(|p| format!("{p:?}").to_lowercase() == s);
    let island = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    Some(vec![match name {
        "bar" => return Some(vec![]),
        "mac" | "mac-clear" => {
            st.cfg.bar.style = rancor_core::config::Style::Mac;
            st.cfg.bar.look = if name == "mac" { Icons::Colour } else { Icons::Clear };
            st.cfg.bar.order = vec![Island::Memory, Island::Ai, Island::Cpu, Island::Status, Island::Pill, Island::Apps, Island::World];
            (st.code, st.bin_full) = (None, true);
            shelves(st);
            return Some(vec![]);
        }
        // A whole screen, for the pictures of the readme.
        "desk" | "desk-find" => {
            pick(st, "mac");
            st.cfg.bar.order.retain(|i| *i != Island::World);
            st.cfg.centre.widgets.retain(|w| *w != rancor_core::config::Piece::World);
            st.cfg.bar.stacks.pop();
            st.small.clear();
            return pick(st, if name == "desk" { "centre" } else { "search" });
        }
        "mac-left" | "mac-right" => {
            pick(st, "mac");
            st.cfg.bar.side = if name == "mac-left" { Edge::Left } else { Edge::Right };
            return Some(vec![]);
        }
        "menu-app" | "menu-app-more" | "menu-options" | "menu-dock" | "menu-stack" | "menu-background" | "stack-fan" | "stack-grid" | "stack-list" => {
            pick(st, "mac");
            let k = &mut st.cfg.bar.stacks[1];
            k.view = match name {
                "stack-grid" => Spread::Grid,
                "stack-list" => Spread::List,
                _ => Spread::Fan,
            };
            let path = k.path.clone();
            st.more = name == "menu-app-more";
            match name {
                "menu-app" | "menu-app-more" => What::Menu(Menu::App(st.tasks[6].id.clone())),
                "menu-options" => What::Menu(Menu::Options(st.tasks[6].id.clone())),
                "menu-background" => What::Menu(Menu::App(st.tasks[3].id.clone())),
                "menu-dock" => What::Menu(Menu::Dock),
                "menu-stack" => What::Menu(Menu::Stack(path)),
                _ => What::Stack(path.clone(), path),
            }
        }
        "menu-edit" => What::Menu(Menu::Known(1)),
        "menu-window" => What::Menu(Menu::Window),
        "menu-system" => What::Menu(Menu::System),
        "bar-music" => {
            st.code = None;
            return Some(vec![]);
        }
        "home" => What::Home,
        "centre" | "centre-edit" => {
            (st.arranging, st.month) = (name == "centre-edit", false);
            // Two more from the same one, which then lie on each other.
            let first = st.notes[0].clone();
            st.notes.extend([701, 702].map(|id| os::notify::Note { id, ..first.clone() }));
            if name == "centre-edit" {
                st.cfg.centre.widgets.truncate(4);
            }
            What::Centre
        }
        "month" => {
            st.month = true;
            What::Home
        }
        "stash" | "todo" => {
            st.tab = if name == "todo" { Tab::Todo } else { Tab::Stash };
            What::Home
        }
        "notes" => {
            st.tab = Tab::Notes;
            What::Home
        }
        "start" => What::Start,
        "search" => {
            st.drafts.insert(Field::Search, TextBox::new("no"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "no");
            What::Start
        }
        "code" => What::Code,
        "update" | "updating" | "updated" | "stuck" => {
            st.update = new_version(name != "updated");
            match name {
                "updating" => st.update.stage = Stage::Fetching(0.46),
                "stuck" => st.update.stage = Stage::Failed(tr("What arrived is not what was published").into()),
                _ => {}
            }
            What::Update
        }
        "clips" | "clips-pictures" | "clips-search" | "clips-empty" | "shot" | "pill-shot" => {
            copy(st);
            if name.ends_with("pictures") {
                st.sort = Sort::Pictures;
            }
            if name.ends_with("search") {
                st.drafts.insert(Field::Clips, TextBox::new("the"));
            }
            if name.ends_with("empty") {
                st.stash = Default::default();
            }
            st.field = Some(Field::Clips);
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = st.newest();
            match name {
                "shot" => What::Shot,
                "pill-shot" => {
                    (st.track, st.code) = (None, None);
                    What::Island(Island::Pill)
                }
                _ => What::Clips,
            }
        }
        "live-music" | "live-timer" | "live-next" | "live-agents" | "live-loads" | "live-rest" | "live-two" | "live-shelf" | "live-drop" | "live-day" | "live-empty" | "live-mirror" | "live-send"
        | "live-sent" | "live-aim" | "live-phone" | "isle" | "open-music" | "open-timer" | "open-rest" | "open-shelf" | "open-day" | "open-drop" => {
            st.cfg.bar.style = rancor_core::config::Style::Mac;
            st.code = None;
            let track = st.track.take();
            let mode = name.trim_start_matches("live-").trim_start_matches("open-");
            st.battery = Some(rancor_platform::power::Battery { percent: 82, charging: true, plugged: true, saver: false, minutes: None });
            let timer = Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true };
            let load = |n: &str, size| Load { part: format!(r"C:\{n}.crdownload"), path: format!(r"C:\{n}"), size, speed: 6.4e6, grew: Instant::now() };
            st.cfg.alerts.agents = Agents::All;
            match mode {
                "music" => st.track = track,
                "timer" => st.timer = Some(timer),
                "next" => st.events[0].start = st.now + 720,
                "agents" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question), agent("Release notes", Phase::Working)]),
                "loads" => st.loads = vec![load("Holiday.mp4", 148_000_000), load("Report.pdf", 3_200_000)],
                "rest" => st.events.clear(),
                "phone" => {
                    crate::phone::sample(st);
                    st.track = track.map(|t| os::media::Track { app: format!("{}com.spotify.client", crate::phone::APP), ..t });
                }
                "day" => st.events[0].start = st.now + 1500,
                "empty" => st.room = Room::Shelf,
                "send" | "sent" | "aim" => {
                    crate::share::sample(st, mode == "sent");
                    (st.room, st.offered, st.to_phone) = (Room::Phone, mode == "aim", mode == "aim");
                }
                "mirror" => (st.room, st.mirror) = (Room::Mirror, Mirror::Denied),
                _ => {
                    st.track = track;
                    st.timer = Some(timer);
                    st.first = Some(Live::Music);
                }
            }
            if matches!(mode, "shelf" | "drop") {
                copy(st);
                st.shot = None;
                st.stash.items.iter_mut().filter(|i| matches!(i.kind, StashKind::Files(_)) && mode == "shelf").for_each(|i| i.pinned = true);
                (st.offered, st.timer, st.room) = (mode == "drop", None, Room::Shelf);
            }
            if name == "isle" {
                return Some(vec![]);
            }
            if name.starts_with("open-") {
                st.monitor = OPENED;
                return Some(vec![]);
            }
            What::Live
        }
        "about" => {
            st.update = new_version(true);
            What::Settings(Page::About)
        }
        "newer" => {
            st.update = new_version(true);
            What::Home
        }
        "switcher" => What::Switcher,
        "windows" => What::Windows("Notes".into()),
        "carried" => What::Carried(61),
        "quick" => What::Quick(Quick::Main),
        "wifi" => What::Quick(Quick::Wifi),
        "bluetooth" => What::Quick(Quick::Bluetooth),
        "sound" => What::Quick(Quick::Sound),
        "power" => What::Quick(Quick::Power),
        "weather" => What::Weather,
        "menu" => What::Menu(Menu::App("Notes".into())),
        "menu-start" => What::Menu(Menu::StartApp("Notes".into())),
        "menu-uninstall" => What::Menu(Menu::Uninstall("Notes".into())),
        "tip" => What::Tip("Visual Studio Code".into()),
        "label" => What::Label("Screenshots".into()),
        "welcome0" => What::Welcome(0),
        "welcome1" => What::Welcome(1),
        "welcome2" => What::Welcome(2),
        "welcome3" => What::Welcome(3),
        "welcome4" => What::Welcome(4),
        "emoji" | "emoji-find" => {
            use rancor_core::emoji::{find, of, Group};
            if name == "emoji" {
                (st.emoji.list, st.emoji.group) = (of(Group::Faces, &[]), Group::Faces);
            } else {
                st.drafts.insert(Field::Emoji, TextBox::new("heart"));
                st.emoji.list = find("heart");
            }
            st.field = Some(Field::Emoji);
            st.selected = 2;
            What::Emoji
        }
        "activity" => {
            const MB: u64 = 1 << 20;
            let names = [
                ("Browser", 14, 0.082, 1840, 2.1e6),
                ("Editor", 9, 0.041, 912, 3.4e5),
                ("Terminal", 3, 0.012, 214, 0.0),
                ("Mail", 2, 0.004, 330, 2e4),
                ("Music", 4, 0.003, 402, 0.0),
                ("Notes", 1, 0.0, 88, 0.0),
                ("Rancor", 2, 0.0, 61, 0.0),
                ("Host Process for Windows Services", 71, 0.0, 820, 9e4),
            ];
            st.activity.list = names
                .iter()
                .map(|n| Line {
                    p: os::procs::Program { exe: n.0.into(), name: n.0.into(), pids: (0..n.1).collect(), cpu: n.2, memory: n.3 * MB, disk: n.4, shared: false },
                    name: n.0.into(),
                    icon: IconRef::App(n.0.into()),
                    windows: vec![1],
                    stays: n.0 == "Rancor",
                })
                .collect();
            st.activity.all = st.activity.list.iter().map(|l| l.p.clone()).collect();
            st.activity.chosen = Some("Editor".into());
            st.field = Some(Field::Activity);
            What::Activity
        }
        "menu-force" => What::Menu(Menu::Force("Editor".into())),
        "messages" | "messages-shut" | "messages-find" => {
            crate::phone::sample(st);
            match name {
                "messages-shut" => {
                    (st.phone.who, st.phone.shut) = (None, Some(os::phone::Shut::Closed));
                    st.phone.talks.clear();
                }
                "messages-find" => {
                    st.drafts.insert(Field::Talks, TextBox::new("mi"));
                    st.field = Some(Field::Talks);
                }
                _ => st.field = Some(Field::Reply),
            }
            What::Messages
        }
        "phone-files" | "phone-pin" | "phone-near" | "phone-closed" | "phone-on" => {
            crate::phone::sample(st);
            let p = &mut st.phone;
            (p.meeting, p.battery) = (true, None);
            match name {
                "phone-files" => {
                    crate::share::sample(st, false);
                    st.shared.public = true;
                }
                "phone-pin" => (p.place, p.pin) = (os::phone::Place::None, Some(("iPhone".into(), "482913".into()))),
                "phone-near" => {
                    p.place = os::phone::Place::None;
                    p.near = vec![os::phone::Near { id: "a".into(), name: "Mia's iPhone".into() }];
                    p.failed = Some(os::phone::Failed::Late);
                }
                "phone-closed" => (p.place, p.meeting) = (os::phone::Place::Closed, false),
                _ => (p.meeting, p.battery) = (false, Some(84)),
            }
            What::Settings(Page::Phone)
        }
        "settings-find" => {
            st.drafts.insert(Field::Settings, TextBox::new("batt"));
            st.field = Some(Field::Settings);
            What::Settings(Page::Power)
        }
        _ => match name.split_once('-') {
            Some(("settings", p)) => What::Settings(page(p)?),
            Some(("widget", i)) => What::Widget(island(i)?),
            Some(("piece", i)) => What::Piece(rancor_core::config::Piece::ALL.into_iter().find(|p| format!("{p:?}").to_lowercase() == i)?),
            Some(("pill", mode)) => {
                let track = st.track.clone();
                if mode != "music" {
                    st.track = None;
                }
                let soon = Instant::now() + Duration::from_secs(60);
                let mode = match mode.strip_prefix("mac-") {
                    Some(m) => {
                        st.cfg.bar.style = rancor_core::config::Style::Mac;
                        m
                    }
                    None => mode,
                };
                match mode {
                    "music" => st.track = track,
                    "title" => (st.track, st.named) = (track, Some(soon)),
                    "power" | "empty" => {
                        st.battery = Some(os::power::Battery {
                            percent: if mode == "power" { 82 } else { 10 },
                            plugged: mode == "power",
                            ..st.battery.unwrap_or(os::power::Battery { percent: 0, charging: false, plugged: false, saver: false, minutes: None })
                        });
                        st.flash = Some((Flash::Power, soon));
                    }
                    "call" | "talking" => {
                        crate::phone::sample(st);
                        st.phone.call = Some(crate::phone::Call { uid: 1, who: "Mia Hansen".into(), app: "iPhone".into(), talking: mode == "talking", yes: mode == "call", no: true });
                    }
                    "taken" => st.flash = Some((Flash::Taken, soon)),
                    "phone" => st.flash = Some((Flash::Phone(Some(84)), soon)),
                    "caps" => st.flash = Some((Flash::Caps(true), soon)),
                    "loaded" => st.flash = Some((Flash::Loaded(r"C:\Windows\notepad.exe".into()), soon)),
                    "mic" => st.flash = Some((Flash::Using("Notes".into(), false), soon)),
                    "loads" => st.loads = vec![Load { part: String::new(), path: r"C:\a.zip".into(), size: 48_000_000, speed: 1e6, grew: Instant::now() }],
                    "toast" => st.toast = st.notes.first().map(|n| Toast { note: n.clone(), until: soon, to: To::Sender }),
                    "agent" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question)]),
                    "agents" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Working), agent("Release notes", Phase::Working)]),
                    "code" => {}
                    "volume" => st.volume_until = Some(soon),
                    "phones" => st.phones = Some(("Studio Headphones".into(), Some(80), soon)),
                    "lyrics" => {
                        st.cfg.home.lyrics = true;
                        st.track = track;
                        if let Some(k) = st.song() {
                            st.lyrics.insert(k, Some(rancor_core::lyrics::Lyrics::parse("[00:00.10]Light on the water, light on the sea")));
                        }
                    }
                    "timer" => st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true }),
                    _ => {}
                }
                st.cfg.alerts.agents = Agents::All;
                if mode != "code" {
                    st.code = None;
                }
                if mode == "next" {
                    st.events[0].start = st.now + 720;
                }
                What::Island(Island::Pill)
            }
            _ => return None,
        },
    }])
}

/// Somebody has been copying for a while; the pictures are the ones Windows comes with.
fn copy(st: &mut State) {
    let utc = os::util::now();
    let mut put = |k, ago, p| {
        st.stash.push(k, utc - ago, p);
    };
    let mut at = 86400 * 3;
    for (i, name) in [
        "Screen\\img105",
        "Wallpaper\\ThemeB\\img25",
        "Wallpaper\\ThemeC\\img30",
        "Screen\\img104",
        "Wallpaper\\ThemeD\\img33",
        "Wallpaper\\ThemeA\\img21",
        "Wallpaper\\Windows\\img19",
        "Screen\\img101",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("C:\\Windows\\Web\\{name}.jpg");
        if let Ok(Pixels { w, h, .. }) = os::image::load(&path, 4096) {
            let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
            put(StashKind::Image(path), at, Some(Picture { w, h, bytes, shot: i % 2 == 1 }));
            at /= 3;
        }
    }
    put(StashKind::Text("#2f7cf6".into()), 400, None);
    put(
        StashKind::Text("The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.\n\nThe boat leaves from the second pier.".into()),
        200,
        None,
    );
    put(StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), r"C:\Windows\win.ini".into()]), 120, None);
    put(StashKind::Text("https://www.rust-lang.org/learn".into()), 50, None);
    if let Some(i) = st.stash.items.iter().find(|i| i.shot()) {
        st.shot = Some(Shot { id: i.id, until: Instant::now() + Duration::from_secs(60), away: false });
    }
}

/// The parts of views, each in a file of its own and without the glass, for putting them together elsewhere.
/// `layers.json` says where everything goes. A view can have a value: `pill-volume:0.4`, `search:timer 10`.
fn layers(gfx: &Rc<Gfx>, demo: impl Fn() -> State, mut icons: std::collections::HashMap<String, Option<Rc<Bitmap>>>, dir: &std::path::Path, names: &[&String], scale: f32) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let sh = &gfx.shared;
    let four = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
    let hex = |c: Color| serde_json::json!([c.r, c.g, c.b, c.a]);
    let mut all = serde_json::Map::new();
    for (n, full) in names.iter().enumerate() {
        let (name, value) = full.split_once(':').unwrap_or((full, ""));
        let mut st = demo();
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            continue;
        };
        let number = value.parse::<f32>().ok();
        match (name, number) {
            ("pill-volume", Some(v)) => st.sound.volume = v,
            ("pill-timer", Some(v)) => st.timer = Some(Timer { total: 600, ends: Instant::now(), paused: None, focus: false }).map(|t| Timer { ends: t.ends + Duration::from_secs_f32(v), ..t }),
            ("switcher", Some(v)) => {
                st.selected = v as usize;
                st.switch.truncate(6);
            }
            ("search", _) if !value.is_empty() => {
                st.drafts.insert(Field::Search, TextBox::new(value));
                st.results = crate::search::results(&st, value);
                st.selected = 0;
            }
            _ => {}
        }
        let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        if let ("centre", Some(v)) = (name, number) {
            ctx.h = v;
        }
        let whole = list.is_empty();
        let parts: Vec<(What, Rect)> = if whole {
            layout::islands(&st, sh, &mut ctx, None).into_iter().map(|(i, r)| (What::Island(i), r)).collect()
        } else {
            let s = views::size(&st, sh, ctx, &list[0]);
            vec![(list[0].clone(), rect(0.0, 0.0, s.0, s.1))]
        };
        for (what, r) in parts {
            let key = match &what {
                What::Island(i) if whole => format!("{full}/{}", format!("{i:?}").to_lowercase()),
                _ => full.to_string(),
            };
            let file = |k: &str| format!("{n}{}{k}.png", if whole { key.rsplit('/').next().unwrap_or("") } else { "" });
            let mut out = Out::default();
            // Twice: the first time finds out which pictures are needed.
            for _ in 0..2 {
                st.icons.borrow_mut().extend(icons.clone());
                let (w, h) = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale, |p| {
                    p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                        let mut ui = Ui::of(p, &st, ctx, &what);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                    });
                    out.movers.iter().for_each(|m| m.paint(p));
                    if let Some((a, h)) = out.body {
                        p.clip(a);
                        p.inner(rect(a.x, a.y, a.w, h), |p| {
                            let mut ui = Ui::of(p, &st, ctx, &what);
                            views::body(&mut ui, &what);
                            let m = ui.out.movers;
                            m.iter().for_each(|m| m.paint(p));
                        });
                        p.unclip();
                    }
                })?;
                os::image::save_png(&dir.join(file("")), &Pixels { w, h, bgra })?;
                for k in st.wanted.borrow_mut().drain() {
                    icons.entry(k.clone()).or_insert_with(|| made_up(gfx, &st, &k).or_else(|| crate::icons::load(&k)).map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                }
            }
            let mut sprites = vec![];
            for (i, s) in out.sprites.iter().enumerate() {
                let (w, h) = ((s.r.w * scale * 1.5).ceil() as u32, (s.r.h * scale * 1.5).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale * 1.5, |p| draw_sprite(p, &st.pal, &s.draw, p.area()))?;
                let name = file(&format!("-{i}"));
                os::image::save_png(&dir.join(&name), &Pixels { w, h, bgra })?;
                sprites.push(serde_json::json!({ "key": s.key, "at": four(s.r), "file": name }));
            }
            let view = serde_json::json!({
                "file": file(""), "at": four(r), "radius": views::radius(&what, r.h), "sprites": sprites,
                "ring": out.ring.map(|(r, q)| serde_json::json!([r.x, r.y, r.w, r.h, q])),
                "wave": out.wave.map(|(r, c)| serde_json::json!({ "at": four(r), "colour": hex(c) })),
                "caret": out.caret.map(four),
                "windows": out.thumbs.iter().map(|(h, r)| serde_json::json!({ "id": h, "at": four(*r) })).collect::<Vec<_>>(),
                "spots": out.spots.iter().map(|s| serde_json::json!({ "name": s.label, "at": four(s.r) })).collect::<Vec<_>>(),
            });
            all.insert(key, view);
        }
        let p = &st.pal;
        all.insert("palette".into(), serde_json::json!({ "accent": hex(p.accent), "text": hex(p.text), "dim": hex(p.dim), "rim": hex(p.rim), "top": hex(p.tint.0), "bottom": hex(p.tint.1) }));
    }
    let _ = std::fs::write(dir.join("layers.json"), serde_json::Value::Object(all).to_string());
    Ok(())
}

fn new_version(newer: bool) -> Update {
    let own = Version::own();
    let item = |t: &str| Note::Item(t.into());
    let notes = vec![
        Note::Head("New".into()),
        item("Rancor updates itself: the pill tells when there is a new version, one click brings it."),
        item("Windows can be moved to another screen by dragging their preview."),
        Note::Head("Better".into()),
        item("Alt+Tab lays windows out wider than tall."),
        item("Notifications show the picture of whoever wrote."),
    ];
    let version = if newer { Version(own.0, own.1 + 1, 0) } else { own };
    let release = Release { version, notes, url: String::new(), api: String::new(), size: 1, sum: String::new(), page: String::new() };
    Update { release: Some(release), stage: Stage::Rest, looked: Some(Date::new(2026, 5, 14).at(16 * 60)) }
}

fn agent(title: &str, phase: Phase) -> Agent {
    Agent { id: title.into(), title: title.into(), project: "Notes".into(), run: String::new(), phase }
}

fn glass(p: &mut Painter, st: &State, r: Rect, radius: f32) {
    for i in (1..=14).rev() {
        let g = i as f32 * 1.6;
        p.fill(rect(r.x - g, r.y - g + 5.0, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, Color::BLACK.alpha(if st.pal.dark { 0.018 } else { 0.007 }));
    }
    plain(p, st, r, radius);
    for l in rancor_compose::edge(&st.pal) {
        let out = l.width / 2.0 - l.inset;
        p.stroke_gradient(r.inset(-out, -out), radius + out, l.width, &l.stops, l.slanted);
    }
}
fn plain(p: &mut Painter, st: &State, r: Rect, radius: f32) {
    // About what the compositor does with the light behind it.
    let t = st.pal.tone;
    p.fill(r, radius, if st.pal.dark { Color::BLACK.alpha((1.0 - t.high) * 0.6) } else { Color::WHITE.alpha(t.low) });
    p.fill_gradient(r, radius, &[(0.0, st.pal.tint.0), (1.0, st.pal.tint.1)], false);
}

/// In a picture of the whole screen the island is open.
const OPENED: isize = -7;

/// Black, as the island is.
fn ink(p: &Painter, r: Rect, radius: f32, hangs: bool) {
    if hangs {
        let (q, e) = (views::live::radius(r.h), views::live::radius(r.h) * 0.55);
        p.fill(rect(r.x, r.y - q, r.w, r.h + q), q, Color::BLACK);
        for (x, mid) in [(r.x - e, r.x - e), (r.right() - 1.0, r.right() + e)] {
            p.arc(mid, r.y + e, e * 1.21, e * 0.42, if x < r.x { 0.0 } else { 0.75 }, if x < r.x { 0.25 } else { 1.0 }, Color::BLACK);
        }
        return;
    }
    let q = radius.min(r.h / 2.0);
    p.fill(r, q, Color::BLACK);
    p.stroke(r, q, 1.0, Color::WHITE.alpha(0.13));
}

/// One view the way the compositor would show it.
pub fn view(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect) -> Out {
    let mut out = Out::default();
    p.inner(r, |p| {
        // The chosen row lies under the text, so it has to be known first.
        p.clip(Rect::default());
        let mut ui = Ui::of(p, st, ctx, w);
        views::draw(&mut ui, w);
        let choice = ui.out.choice;
        p.unclip();
        if let Some((r, q)) = choice {
            p.fill(r, q, st.pal.raised);
        }
        let mut ui = Ui::of(p, st, ctx, w);
        views::draw(&mut ui, w);
        out = ui.out;
        if let Some((r, q)) = out.ring {
            p.stroke(r, q, 2.0, st.pal.accent);
        }
        for s in &out.sprites {
            draw_sprite(p, &st.pal, &s.draw, s.r);
        }
        out.movers.iter().for_each(|m| m.paint(p));
        if let Some((r, c)) = out.wave {
            for i in 0..5 {
                let h = r.h * [0.45, 0.8, 1.0, 0.6, 0.3][i];
                let w = r.w / 5.0;
                p.fill(rect(r.x + i as f32 * w, r.cy() - h / 2.0, w * 0.62, h), w * 0.31, c);
            }
        }
        if let Some((r, t, s)) = &out.marquee {
            p.text(t, *r, *s);
        }
        if let Some(r) = out.caret {
            p.fill(r, 0.8, st.pal.accent);
        }
        for (_, r, icon) in &out.minis {
            p.fill_gradient(*r, 3.5, &[(0.0, rgb(0xf3f5fb)), (1.0, rgb(0xc9d2ea))], false);
            let n = r.w.max(r.h) * 0.44;
            if let Some(b) = icon {
                p.image_fit(b, rect(r.right() - n * 0.78, r.bottom() - n * 0.78, n, n), 1.0);
            }
        }
        for (_, r) in &out.thumbs {
            p.fill_gradient(*r, 9.0, &[(0.0, rgb(0x2b3350)), (1.0, rgb(0x10131f))], false);
        }
        if let Some((r, h)) = out.body {
            p.clip(r);
            p.inner(rect(r.x, r.y, r.w, h), |p| {
                let mut ui = Ui::of(p, st, ctx, w);
                views::body(&mut ui, w);
                let o = ui.out;
                o.movers.iter().for_each(|m| m.paint(p));
                if let Some((r, q)) = o.ring {
                    p.stroke(r, q, 2.0, st.pal.accent);
                }
                if let Some(c) = o.caret {
                    p.fill(c, 0.8, st.pal.accent);
                }
            });
            p.unclip();
        }
    });
    out
}
/// An icon for an app that is not on this computer.
fn made_up(gfx: &Rc<Gfx>, st: &State, key: &str) -> Option<Pixels> {
    if let Some((look, id)) = key.strip_prefix(crate::icons::TILE).and_then(|k| k.split_once(':')) {
        let p = made_up(gfx, st, id)?;
        return Some(os::tile::tile(&p, 112, os::tile::Look { clear: look.starts_with('c'), dark: look.ends_with('d') }));
    }
    let id = key;
    let (glyph, top, low) = match st.apps.iter().find(|a| a.id == id)?.name.as_str() {
        "Notepad" => ('\u{E70F}', 0x5cc8ff, 0x1d7be0),
        "Calculator" => ('\u{E8EF}', 0x5b5f6b, 0x2c2f38),
        "Paint" => ('\u{E790}', 0xff9f6b, 0xe0457b),
        "Terminal" => ('\u{E756}', 0x3b3f4c, 0x15171d),
        "Notes" => ('\u{E70B}', 0xffd95a, 0xf5a524),
        _ => return None,
    };
    let all = rect(0.0, 0.0, 256.0, 256.0);
    let bgra = gfx.offscreen(256, 256, 1.0, |p| {
        p.fill_gradient(all, 58.0, &[(0.0, rgb(top)), (1.0, rgb(low))], false);
        p.icon(glyph, all, 132.0, Color::WHITE);
    });
    Some(Pixels { w: 256, h: 256, bgra: bgra.ok()? })
}

/// With `soft` the views lie on a whole screen and have that picture under their glass, else the view is all there is.
fn paint(gfx: &Rc<Gfx>, st: &State, list: &[What], scale: f32, soft: Option<Option<&Pixels>>) -> Result<(u32, u32, Vec<u8>)> {
    let sh = &gfx.shared;
    let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    let (w, h) = match list.first() {
        _ if soft.is_some() => (1536.0, 960.0),
        None if st.mac() => (1536.0, 864.0),
        None => (1920.0, 130.0),
        Some(x) => {
            let s = views::size(st, sh, ctx, x);
            (s.0 + 80.0, s.1 + 80.0)
        }
    };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let px = gfx.offscreen(pw, ph, scale, |p| {
        match &st.wallpaper {
            Some(b) => p.image(b, p.area(), 0.0, 1.0),
            None => p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
        }
        match list.first().filter(|_| soft.is_none()) {
            None => {
                if st.mac() {
                    (ctx.w, ctx.h) = (w, h);
                }
                let open = (st.monitor == OPENED).then(|| (Island::Pill, views::size(st, sh, ctx, &What::Live)));
                let all = layout::islands(st, sh, &mut ctx, open);
                let under = |p: &Painter, r: Rect, q: f32| {
                    if let Some(s) = soft.flatten() {
                        let k = s.w as f32 / w;
                        let c = s.cut(rect(r.x * k, r.y * k, r.w * k, r.h * k));
                        p.image(&Bitmap::new(c.w, c.h, c.bgra), r, q, 1.0);
                    }
                };
                for (i, r) in all {
                    let r = if st.cfg.bar.edge == Edge::Bottom { r.offset(0.0, h - ctx.h) } else { r };
                    let what = if i == Island::Pill && open.is_some() { What::Live } else { What::Island(i) };
                    match crate::surface::Surface::coat(st, &what) {
                        Coat::Full => {
                            under(p, r, views::radius(&what, r.h));
                            glass(p, st, r, views::radius(&what, r.h));
                        }
                        Coat::Flat => {
                            under(p, r, 0.0);
                            plain(p, st, r, 0.0);
                        }
                        Coat::Ink => ink(p, r, views::radius(&what, r.h), st.hangs(&what)),
                        Coat::Bare => {}
                    }
                    view(p, st, ctx, &what, r);
                }
                // Above the dock.
                ctx.h = h - 90.0;
                for x in list {
                    let (vw, vh) = views::size(st, sh, ctx, x);
                    let r = if *x == What::Centre { rect(w - vw - 10.0, 38.0, vw, vh) } else { rect((w - vw) / 2.0, 150.0, vw, vh) };
                    under(p, r, views::radius(x, r.h));
                    glass(p, st, r, views::radius(x, r.h));
                    view(p, st, ctx, x, r);
                }
            }
            Some(x) => {
                let r = rect(40.0, 40.0, w - 80.0, h - 80.0);
                match crate::surface::Surface::coat(st, x) {
                    Coat::Full => glass(p, st, r, views::radius(x, r.h)),
                    Coat::Ink => ink(p, r, views::radius(x, r.h), false),
                    _ => {}
                }
                view(p, st, ctx, x, r);
            }
        }
    })?;
    Ok((pw, ph, px))
}

/// Folders and minimised windows for the dock.
fn shelves(st: &mut State) {
    use rancor_core::config::Stack;
    use rancor_core::listing::{Item, Kind};
    let item = |path: &str, folder: bool| {
        let name = path.rsplit('\\').next().unwrap_or(path).to_string();
        Item { kind: Kind::of(&name, folder), name, path: path.into(), size: 1, modified: 0, added: 0, hidden: false, from: None }
    };
    let v: Vec<Item> = [
        ("Screen\\img105.jpg", false),
        ("Wallpaper\\ThemeB\\img25.jpg", false),
        ("Screen", true),
        ("Wallpaper\\ThemeC\\img30.jpg", false),
        ("Screen\\img104.jpg", false),
        ("4K", true),
        ("Wallpaper\\Windows\\img19.jpg", false),
    ]
    .map(|(p, d)| item(&format!("C:\\Windows\\Web\\{p}"), d))
    .into();
    st.shelves.insert(st.folder(rancor_core::config::DOWNLOADS), Some(v.clone()));
    let web = r"C:\Windows\Web".to_string();
    st.shelves.insert(web.clone(), Some(v));
    st.cfg.bar.stacks.push(Stack { path: web, pile: true, ..Default::default() });
    let id = st.tasks[3].id.clone();
    st.background.insert(id, vec![1]);
    st.small = vec![61, 41];
    st.shapes = [(61, 1.5), (41, 0.8)].into();
}

/// A made-up day, so that every view has something to show.
fn layouts() -> Vec<rancor_core::tiling::Arrangement> {
    let of = |name: &str, n| rancor_core::tiling::Arrangement { name: name.into(), seats: vec![Default::default(); n] };
    vec![of("Work", 4), of("Writing", 2)]
}
fn demo(dark: bool, wall: Option<&str>, accent: Option<Color>) -> State {
    let mut cfg = Config::default();
    cfg.general.name = "Ada".into();
    cfg.bar.order = vec![Island::Memory, Island::Cpu, Island::Ai, Island::Status, Island::Pill, Island::Apps, Island::Wallpaper, Island::Github, Island::World];
    cfg.feeds.world = "Europe/London".into();
    cfg.weather.town = Some(Town { name: "Kraków".into(), region: "Małopolskie, Polska".into(), lat: 50.0, lon: 20.0 });
    let kept = |name: &str, dark, wall: &str| rancor_core::config::Dress { name: name.into(), dark, wallpaper: wall.into(), ..Default::default() };
    cfg.themes.kept = vec![kept("Paper", false, r"C:\Dunes.jpg"), kept("Midnight", true, r"C:\Aurora.jpg")];
    (cfg.themes.sun, cfg.themes.night, cfg.lock.on) = (true, "Midnight".into(), true);
    cfg.feeds.github = "ada".into();
    cfg.bar.hidden_apps = vec!["Hidden".into()];
    let mut st = State::new(cfg, os::util::SystemLook { dark, transparency: true, animations: true, h24: true, polish: false });
    let day = Date::new(2026, 5, 14);
    (st.now, st.day) = (day.at(16 * 60 + 29), day);
    st.layouts = layouts();
    st.user = "Ada Nowak".into();
    let picture = match wall {
        Some(f) => os::image::load(f, if accent.is_some() { 4096 } else { 480 }).ok(),
        None => None,
    };
    if let (None, Some(a)) = (&picture, accent) {
        st.accent = a;
        st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
    }
    if let Some(mut p) = picture {
        match accent {
            Some(a) => {
                st.accent = a;
                st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
            }
            None => {
                st.accent = rancor_core::color::accent(&p.rgba()).unwrap_or(st.accent);
                p.blur(9);
            }
        }
        st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
    }
    st.pal = Palette::new(dark, st.accent, st.cfg.look.tint);
    let app = |id: &str, name: &str, t: &str| os::apps::App { id: id.into(), name: name.into(), target: t.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer", "Explorer", ""),
        app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Notepad", ""),
        app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator", ""),
        app("Microsoft.Paint_8wekyb3d8bbwe!App", "Paint", ""),
        app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", ""),
        app("MSEdge", "Microsoft Edge", ""),
        app("Notes", "Notes", ""),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "Settings", ""),
    ];
    let notes = &mut st.apps[6];
    (notes.target, notes.remove) = (r"C:\Program Files\Notes\notes.exe".into(), Remove::Entry(Entry { name: "Notes".into(), ..Default::default() }));
    let ids: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    st.taskbar_pins = ids[..5].to_vec();
    st.tasks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Task { id: id.clone(), windows: if i % 2 == 0 { (0..1 + i as isize / 3).map(|k| (i * 10) as isize + k + 1).collect() } else { vec![] }, pinned: i < 5 })
        .collect();
    for t in &st.tasks {
        for w in &t.windows {
            st.owner.insert(*w, t.id.clone());
            let title = match w {
                1 => "Pictures",
                21 => "Calculator",
                41 => "cargo build",
                42 => "~/projects",
                61 => "Packing list",
                62 => "Recipes",
                _ => "Ideas for the garden",
            };
            st.wins.push(os::wins::Win { hwnd: *w, title: title.into(), aumid: t.id.clone(), exe: String::new(), pid: 1, minimized: w % 4 == 3, monitor: 1 });
        }
    }
    st.active = 21;
    st.attention.insert(61);
    st.switch = st.wins.iter().map(|w| w.hwnd).collect();
    st.selected = 1;
    let mut cover = vec![];
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 60.0).hypot(y as f32 - 38.0) / 26.0).min(1.0);
            cover.extend_from_slice(&[(150.0 - 70.0 * d) as u8, (120.0 + 60.0 * (1.0 - d)) as u8, (240.0 - 60.0 * d - y as f32 * 0.6) as u8, 255]);
        }
    }
    let cover = Arc::new(Pixels { w: 96, h: 96, bgra: cover });
    let tint = rancor_core::color::accent(&cover.rgba());
    st.cover = Some((cover.clone(), Bitmap::new(96, 96, cover.bgra.clone()), tint));
    st.track = Some(os::media::Track {
        app: "MSEdge".into(),
        title: "Northern Lights".into(),
        artist: "The Quiet Hours".into(),
        cover: Some(cover),
        playing: true,
        position: 83.0,
        duration: 214.0,
        at: Instant::now(),
        can_next: true,
        can_prev: true,
        can_seek: true,
        sources: 2,
    });
    let dev = |id: &str, name: &str, h| os::audio::Device { id: id.into(), name: name.into(), headphones: h };
    let ses = |exe: &str, volume, muted| os::audio::Session { exe: exe.into(), volume, muted, playing: true };
    st.sound = os::audio::Sound {
        volume: 0.62,
        muted: false,
        device: "a".into(),
        devices: vec![dev("a", "Headphones", true), dev("b", "Desk speakers", false)],
        sessions: vec![ses(r"C:\Windows\explorer.exe", 0.8, false), ses(r"C:\Windows\notepad.exe", 0.4, true), ses("", 0.5, false)],
    };
    let wifi = |s: &str, signal, secure, known, connected| os::net::Wifi { ssid: s.into(), signal, secure, known, connected, profile: String::new() };
    let bt = |n: &str, connected, battery| os::net::Bluetooth { name: n.into(), connected, battery };
    st.net = os::net::Net {
        online: true,
        name: "Lighthouse".into(),
        wireless: true,
        bars: 3,
        wifi: Some(true),
        bluetooth: Some(true),
        networks: vec![wifi("Lighthouse", 90, true, true, true), wifi("Harbour Guest", 70, false, false, false), wifi("Library", 40, true, false, false)],
        blocked: false,
        failed: Some("Harbour Guest".into()),
        devices: vec![bt("Headphones", true, Some(80)), bt("Keyboard", false, None)],
    };
    st.wifi_ask = Some("Library".into());
    {
        use os::system::*;
        let screen = |id: &str, name: &str, primary| Display {
            id: id.into(),
            name: name.into(),
            primary,
            size: (1920, 1080),
            hz: 144,
            sizes: vec![(1920, 1080), (1680, 1050), (1600, 900), (1280, 720)],
            rates: vec![144, 60],
            scale: 125,
            scales: vec![100, 125, 150, 175],
            best: 125,
        };
        let starts = |name: &str, on, shared| Startup { name: name.into(), exe: name.into(), on, shared, ..Default::default() };
        st.sys = System {
            pointers: (vec!["Windows Aero".into(), "Windows Black".into()], "Windows Aero".into()),
            sounds: (vec![(".Default".into(), "Windows".into()), (".None".into(), tr("None").into())], ".Default".into()),
            displays: vec![screen(r"\\.\DISPLAY1", "", true), screen(r"\\.\DISPLAY2", "Studio 27", false)],
            startup: vec![starts("Notes", true, false), starts("Player", false, false), starts("Terminal", true, true)],
            rest: [Rest { screen: 10, sleep: 30 }, Rest { screen: 5, sleep: 15 }],
            input: Input { speed: 10, acceleration: true, lines: 3, left_handed: false, repeat: 31, delay: 1 },
            computer: Computer {
                name: "LIGHTHOUSE".into(),
                model: "Framework 13".into(),
                processor: "AMD Ryzen 7 7840U".into(),
                graphics: vec!["Radeon 780M".into()],
                memory: 32 << 30,
                windows: "Windows 11 Home 25H2".into(),
                build: "26200.1".into(),
                up: 93_000,
            },
            dark_apps: dark,
            junk: rancor_platform::tidy::Junk::ALL.iter().enumerate().map(|(n, j)| (*j, n % 3 != 1)).collect(),
            tidied: true,
            opens: rancor_platform::defaults::Kind::ALL.iter().zip(["Photos", "Microsoft Edge", "Media Player", "Media Player", "Notepad"]).map(|(k, n)| (*k, n.into(), false)).collect(),
        };
        const G: u64 = 1 << 30;
        st.drives = vec![os::stats::Disk { letter: 'C', label: "Windows".into(), free: 182 * G, total: 476 * G }];
        st.parts = vec![(Part::Documents, 21 * G), (Part::Downloads, 44 * G), (Part::Pictures, 18 * G), (Part::Media, 37 * G), (Part::Apps, 71 * G), (Part::Data, 52 * G)];
    }
    st.battery = Some(os::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: Some(312) });
    st.screens = vec![os::power::Screen { monitor: 1, level: 0.7 }];
    st.mode = Some(os::power::Mode::Balanced);
    st.plans = vec![os::power::Plan { id: 1, name: "Balanced".into(), active: true }, os::power::Plan { id: 2, name: "High performance".into(), active: false }];
    const GB: u64 = 1 << 30;
    let disk = |letter, label: &str, free, total| os::stats::Disk { letter, label: label.into(), free: free * GB, total: total * GB };
    st.stats = os::stats::Stats { cpu: 0.41, mem_used: 27 * GB, mem_total: 32 * GB, disks: vec![disk('C', "", 296, 953), disk('D', "Games", 120, 1862)], down: 1.4e6, up: 9.2e4 };
    st.cpu = (0..60).map(|i| 0.25 + 0.2 * (i as f32 * 0.35).sin().abs() + if i % 13 == 0 { 0.25 } else { 0.0 }).collect();
    st.traffic = (0..60).map(|i| (6e5 + 5e5 * (i as f32 * 0.3).sin(), 1e5 + 8e4 * (i as f32 * 0.5).cos())).collect();
    st.top = [("explorer", 0.12, 900), ("notepad", 0.06, 420), ("regedit", 0.02, 300), ("write", 0.01, 210), ("hh", 0.01, 120), ("splwow64", 0.0, 80)]
        .iter()
        .map(|p| os::stats::Process { exe: format!(r"C:\Windows\{}.exe", p.0), cpu: p.1, memory: p.2 << 20 })
        .collect();
    let utc = os::util::now();
    let note =
        |id, app: &str, aumid: &str, title: &str, body: &str, ago| os::notify::Note { id, app: app.into(), aumid: aumid.into(), title: title.into(), body: body.into(), at: utc - ago, face: None };
    st.notes = vec![
        note(1, "Mail", "MSEdge", "Olek Kowal", "Are we still on for tomorrow? I can bring the prints.", 240),
        note(2, "Calendar", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Design review", "Starts in 15 minutes in the small room", 3000),
    ];
    st.code = Some(Code { digits: "482913".into(), from: "Messages".into(), copied: false, until: Instant::now() + Duration::from_secs(60) });
    for (t, k) in [
        (500, StashKind::Text("https://www.rust-lang.org/learn".into())),
        (90, StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), "b".into()])),
        (40, StashKind::Text("Meet at the north entrance, 13:00".into())),
        (5, StashKind::Code { code: "482913".into(), from: "Messages".into() }),
    ] {
        st.stash.push(k, utc - t, None);
    }
    st.stash.items[1].pinned = true;
    st.todos = [("Send the invoice", false), ("Water the plants", false), ("Book train tickets", true)].iter().map(|t| Todo { text: t.0.into(), done: t.1, day }).collect();
    let ev = |t: &str, place: &str, d: i64, m: i64, len: i64| Event { title: t.into(), place: place.into(), start: day.add(d).at(m), end: day.add(d).at(m + len), all_day: false };
    st.events = vec![ev("Design review", "Small room", 0, 990, 45), ev("Dinner with Ola", "", 0, 1140, 90), ev("Dentist", "", 2, 600, 30), ev("Release day", "", 4, 540, 60)];
    st.own = vec![OwnEvent { title: "Call the bank".into(), start: day.at(17 * 60 + 30) }];
    st.weather = Some(Weather {
        temp: 17.0,
        feels: 15.4,
        wind: 14.0,
        humidity: 62.0,
        sky: Sky::Partly,
        day: true,
        hours: (0..24).map(|i| (((16 + i) % 24) as u8, 17.0 - i as f32 * 0.4, if i % 5 == 3 { Sky::Rain } else { Sky::Partly }, i as f32 * 7.0 % 60.0)).collect(),
        days: (0..7).map(|i| (day.add(i), 6.0 + i as f32, 15.0 + (i % 3) as f32 * 2.0, [Sky::Partly, Sky::Rain, Sky::Clear][i as usize % 3])).collect(),
    });
    let win = |label: &str, used, left, length| Window { label: label.into(), used, resets_at: utc + left, length };
    let plan = |id: &str, name: &str, maker: &str, windows, ago| Plan { id: id.into(), name: name.into(), maker: maker.into(), windows, seen: utc - ago, spare: 0 };
    st.accounts = vec![
        plan("claude", "Claude", "Claude", vec![win("", 58.0, 7200, 18000), win("", 34.0, 4 * 86400, 7 * 86400)], 0),
        plan("codex", "Codex", "Codex", vec![win("", 81.0, 9000, 18000), win("", 61.0, 2 * 86400, 7 * 86400)], 4000),
    ];
    st.found = crate::jobs::Found { t3: Some(2), own: vec![] };
    st.github = (0..200).map(|i| (day.add(i - 199), [0, 2, 1, 3, 4, 0, 1][(i * i) as usize % 7], (i * i) as u32 % 7 * 2)).map(|(d, l, n)| (d, l, if l == 0 { 0 } else { n.max(1) })).collect();
    for d in 0..7 {
        for (i, a) in ids.iter().enumerate().take(5) {
            st.screen.add(day.add(-d), a, 900 * (5 - i as i64) + d * 700);
        }
    }
    st.recent = vec![("notepad.exe".into(), r"C:\Windows\notepad.exe".into()), ("win.ini".into(), r"C:\Windows\win.ini".into())];
    st.wallpapers = os::wallpaper::choices(12);
    st.towns = vec![];
    st
}
