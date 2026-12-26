//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use rancor_compose::painter::Shared;
use rancor_core::config::Live;
use rancor_core::i18n::tr;
use rancor_core::rect;
use rancor_core::removal::{self, Remove};
use rancor_core::stash::StashKind;
use std::rc::Rc;

use rancor_platform::wins::Spot as To;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
    /// The keys that do the same.
    keys: String,
}
/// How high a line is; the menus of the other style are as tight as those of a Mac.
fn row(st: &State) -> f32 {
    if st.mac() {
        28.0
    } else {
        34.0
    }
}
const HIGH: f32 = 24.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// Marks the name of a group of lines.
const HEAD: char = '\u{2007}';
/// No picture, only the room for one.
const BLANK: char = '\u{A0}';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
pub fn force(st: &State, exe: &str) -> String {
    let name = st.activity.list.iter().find(|l| l.p.exe == exe).map_or(exe, |l| l.name.as_str());
    tr("Force {} to quit?").replace("{}", name)
}
fn items(st: &State, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false, keys: String::new() });
    let head = |label: &str| Some(Item { glyph: HEAD, label: label.into(), act: Act::None, bad: false, keys: String::new() });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true, keys: String::new() });
    match m {
        Menu::System => vec![
            i(g::INFO, tr("About this PC"), Act::Open(What::Settings(Page::Computer))),
            None,
            i(g::SETTINGS, tr("System settings…"), Act::Open(What::Settings(Page::Display))),
            i(g::APPS, tr("Rancor settings…"), Act::Open(What::Settings(Page::General))),
            None,
            i(g::SPEED, tr("Activity Monitor"), Act::Open(What::Activity)),
            None,
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
            None,
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
        ],
        Menu::Front => {
            let Some(id) = st.front().map(String::from) else {
                return vec![
                    i(g::BRUSH, tr("Change the wallpaper"), Act::Open(What::Widget(rancor_core::config::Island::Wallpaper))),
                    i(g::SCREEN, tr("Screen settings"), Act::Open(What::Settings(Page::Display))),
                ];
            };
            let mut v = vec![
                i(g::ADD, tr("New window"), Act::NewWindow(id.clone())),
                None,
                i(g::HIDE, &tr("Hide {}").replace("{}", &st.app_name(&id)), Act::Hide(id.clone())),
                i(g::HIDE, tr("Hide the others"), Act::HideOthers(id.clone())),
                None,
                i(g::CLOSE, &tr("Quit {}").replace("{}", &st.app_name(&id)), Act::CloseApp(id.clone())),
            ];
            if !id.eq_ignore_ascii_case(rancor_core::tasks::EXPLORER) {
                v.push(bad(g::STOP, tr("End task"), Act::EndTask(id)));
            }
            v
        }
        Menu::Known(n) => {
            use rancor_core::menubar::Does;
            let line = |(label, does): (&'static str, Does)| {
                let (act, keys) = match does {
                    Does::Keys(k) => (Act::Press(k), rancor_core::menubar::shown(k)),
                    Does::Clips => (Act::Open(What::Clips), String::new()),
                    Does::Close => (Act::CloseWindow(st.active), String::new()),
                };
                Item { glyph: sign(label), label: tr(label).into(), act, bad: false, keys }
            };
            st.known_menus().get(*n).map_or(vec![], |p| p.lines.iter().map(|l| l.map(line)).collect())
        }
        Menu::Real(h, _) | Menu::Further(h, _) => {
            let line = |(at, l): &(usize, rancor_core::menubar::Line)| {
                let act = match l.more {
                    _ if l.off => Act::None,
                    Some(m) => Act::Sub(Menu::Further(m, *at as u32)),
                    None => Act::Command(*h, *at as u32),
                };
                Item { glyph: if l.tick { g::CHECK } else { BLANK }, label: l.label.clone(), act, bad: false, keys: l.keys.clone() }
            };
            let v: Vec<_> = st.lines.get(h).map_or(vec![], |v| v.iter().map(|l| l.as_ref().map(line)).collect());
            if v.is_empty() {
                vec![Some(Item { glyph: BLANK, label: tr("Nothing here").into(), act: Act::None, bad: false, keys: String::new() })]
            } else {
                v
            }
        }
        Menu::Window => {
            let mut v = vec![
                i(g::MINIMIZE, tr("Minimise"), Act::Hide(String::new())),
                i(g::MAXIMIZE, tr("Fill the screen"), Act::Arrange(To::Fill)),
                i(g::MIDDLE, tr("To the middle"), Act::Arrange(To::Middle)),
                None,
                i(g::HALF[0], tr("Left half"), Act::Arrange(To::Left)),
                i(g::HALF[1], tr("Right half"), Act::Arrange(To::Right)),
                i(g::HALF[0], tr("Left third"), Act::Arrange(To::Third(0))),
                i(g::MIDDLE, tr("Middle third"), Act::Arrange(To::Third(1))),
                i(g::HALF[1], tr("Right third"), Act::Arrange(To::Third(2))),
            ];
            if !st.layouts.is_empty() {
                v.push(None);
                v.extend(st.layouts.iter().take(6).enumerate().map(|(n, l)| i(g::APPS, &l.name, Act::Layout(n))));
            }
            let id = st.front().unwrap_or_default();
            let mine: Vec<_> = st.wins.iter().filter(|w| st.owner.get(&w.hwnd).is_some_and(|o| o == id)).take(9).collect();
            if !mine.is_empty() {
                v.push(None);
            }
            v.extend(mine.into_iter().map(|w| i(if w.hwnd == st.active { g::CHECK } else { g::WINDOW }, &w.title, Act::Window(w.hwnd))));
            v
        }
        Menu::Bin => {
            let mut v = vec![i(g::FOLDER, tr("Open"), Act::Url("shell:RecycleBinFolder".into()))];
            if st.bin_full {
                v.extend([None, i(g::DELETE, tr("Empty the Recycle Bin…"), Act::Open(What::Menu(Menu::EmptyBin)))]);
            }
            v
        }

        Menu::Choices => st.choices.iter().map(|(name, on, act)| i(if *on { g::CHECK } else { BLANK }, name, act.clone())).collect(),
        Menu::EmptyBin => {
            let first = Item { glyph: QUESTION, label: tr("Delete everything in it for good?").into(), act: Act::None, bad: false, keys: String::new() };
            vec![Some(first), None, bad(g::DELETE, tr("Empty"), Act::EmptyBin), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::Program(exe) => {
            let Some(l) = st.activity.list.iter().find(|l| l.p.exe == *exe) else { return vec![] };
            let mut v = vec![];
            if !l.windows.is_empty() {
                v.push(i(g::CLOSE, tr("Quit"), Act::QuitProgram(exe.clone())));
            }
            v.push(bad(g::STOP, tr("Force quit"), Act::Open(What::Menu(Menu::Force(exe.clone())))));
            if exe.contains('\\') {
                v.extend([None, i(g::FOLDER, tr("Show in folder"), Act::Reveal(exe.clone()))]);
            }
            v
        }
        Menu::Force(exe) => {
            let first = Item { glyph: QUESTION, label: force(st, exe), act: Act::None, bad: false, keys: String::new() };
            let more = Item { glyph: HEAD, label: tr("What is not saved in it is lost").into(), act: Act::None, bad: false, keys: String::new() };
            vec![Some(first), Some(more), None, bad(g::STOP, tr("Force quit"), Act::ForceQuit(exe.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::App(id) if st.mac() => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let wins: Vec<_> = t.map_or(vec![], |t| t.windows.clone());
            let game = id.starts_with("steam:");
            let mut v = vec![];
            for w in st.wins.iter().filter(|w| wins.contains(&w.hwnd)).take(12) {
                let glyph = if w.hwnd == st.active && !w.minimized {
                    g::CHECK
                } else if w.minimized {
                    g::MINIMIZE
                } else {
                    BLANK
                };
                v.push(i(glyph, &w.title, Act::Window(w.hwnd)));
            }
            if !v.is_empty() {
                v.push(None);
            }
            if wins.is_empty() {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            } else if !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            }
            v.push(None);
            v.push(i(g::MORE, tr("Options"), Act::Sub(Menu::Options(id.clone()))));
            if !wins.is_empty() {
                v.push(None);
                v.push(i(g::APPS, tr("Show all windows"), Act::Overview(Some(id.clone()))));
                v.push(i(g::HIDE, tr("Hide"), if st.more { Act::HideOthers(id.clone()) } else { Act::Hide(id.clone()) }));
                if st.more {
                    if let Some(Some(l)) = v.last_mut() {
                        l.label = tr("Hide the others").into();
                    }
                }
                let hung = wins.iter().any(|h| rancor_platform::wins::hung(*h));
                // Explorer is also the desktop.
                if (st.more || hung) && !id.eq_ignore_ascii_case(rancor_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("Force quit"), Act::EndTask(id.clone())));
                } else {
                    v.push(i(g::CLOSE, tr("Quit"), Act::CloseApp(id.clone())));
                }
            } else if st.background.contains_key(id) {
                v.push(None);
                v.push(i(g::STOP, tr("Stop running in the background"), Act::StopBackground(id.clone())));
            }
            v
        }
        Menu::Options(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let on = |on: bool| if on { g::CHECK } else { BLANK };
            let keep = t.is_some_and(|t| t.pinned);
            let mut v = vec![i(on(keep), tr("Keep in Dock"), if keep { Act::Unpin(id.clone()) } else { Act::Pin(id.clone()) })];
            if !id.starts_with("steam:") {
                v.push(i(on(st.at_login), tr("Open at login"), Act::Login(id.clone(), !st.at_login)));
            }
            v.extend(search::place(st, id).map(|(_, _, act)| i(BLANK, tr("Show in Files"), act)));
            v.push(None);
            v.push(if st.cfg.bar.icons.contains_key(id) { i(BLANK, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(BLANK, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(BLANK, tr("Hide from Dock"), Act::HideApp(id.clone())));
            if !id.starts_with("steam:") {
                v.push(None);
                v.push(i(BLANK, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            if t.is_some_and(|t| !t.windows.is_empty()) && !id.eq_ignore_ascii_case(rancor_core::tasks::EXPLORER) {
                v.push(bad(BLANK, tr("Force quit"), Act::EndTask(id.clone())));
            }
            v
        }
        Menu::Piece(p) => {
            let p = *p;
            vec![bad(g::CLOSE, tr("Remove"), Act::Set(Rc::new(move |c| c.desktop.widgets.retain(|w| w.piece != p)))), None, i(g::ADD, tr("More widgets…"), Act::Open(What::Settings(Page::Desktop)))]
        }
        Menu::Dock => {
            use rancor_core::config::{Edge, Hide};
            let b = &st.cfg.bar;
            let on = |on: bool| if on { g::CHECK } else { BLANK };
            let set = |f: fn(&mut rancor_core::config::Bar)| Act::Set(Rc::new(move |c| f(&mut c.bar)));
            let side = |e: Edge| Act::Set(Rc::new(move |c| c.bar.side = e));
            vec![
                i(on(b.hide == Hide::Always), tr("Hide automatically"), set(|b| b.hide = if b.hide == Hide::Always { Hide::Never } else { Hide::Always })),
                i(on(b.magnify), tr("Magnification"), set(|b| b.magnify ^= true)),
                i(on(b.minimise), tr("Minimise windows into their app"), set(|b| b.minimise ^= true)),
                None,
                head(tr("Position on screen")),
                i(on(b.side == Edge::Left), tr("Left"), side(Edge::Left)),
                i(on(b.side == Edge::Bottom), tr("Bottom"), side(Edge::Bottom)),
                i(on(b.side == Edge::Right), tr("Right"), side(Edge::Right)),
                None,
                i(g::SETTINGS, tr("Dock settings…"), Act::Open(What::Settings(Page::Bar))),
            ]
        }
        Menu::Stack(path) => {
            use rancor_core::config::{Rank, Spread};
            let Some(k) = st.stack(path) else { return vec![] };
            let on = |on: bool| if on { g::CHECK } else { BLANK };
            let set = |f: Rc<dyn Fn(&mut rancor_core::config::Stack)>| {
                let path = path.clone();
                Act::Set(Rc::new(move |c| c.bar.stacks.iter_mut().filter(|s| s.path == path).for_each(|s| f(s))))
            };
            let mut v = vec![];
            if !matches!(st.shelves.get(&st.folder(path)), Some(None)) {
                v.push(head(tr("Sort by")));
                v.extend(
                    [(Rank::Name, tr("Name")), (Rank::Added, tr("Date added")), (Rank::Modified, tr("Date changed")), (Rank::Kind, tr("Kind"))]
                        .map(|(r, n)| i(on(k.sort == r), n, set(Rc::new(move |s| s.sort = r)))),
                );
                v.push(head(tr("Display as")));
                v.extend([(false, tr("Folder")), (true, tr("Stack"))].map(|(p, n)| i(on(k.pile == p), n, set(Rc::new(move |s| s.pile = p)))));
                v.push(head(tr("View content as")));
                let ways = [(Spread::Fan, tr("Fan")), (Spread::Grid, tr("Grid")), (Spread::List, tr("List")), (Spread::Auto, tr("Automatic"))];
                // At the sides there is no room for a fan.
                v.extend(ways.into_iter().filter(|w| w.0 != Spread::Fan || !st.cfg.bar.side.upright()).map(|(w, n)| i(on(k.view == w), n, set(Rc::new(move |s| s.view = w)))));
                v.push(None);
            }
            let gone = path.clone();
            v.push(i(BLANK, tr("Remove from Dock"), Act::Set(Rc::new(move |c| c.bar.stacks.retain(|s| s.path != gone)))));
            v.push(i(g::FOLDER, &tr("Open {}").replace("{}", &format!("“{}”", super::stack::name(st, path))), Act::Url(st.folder(path))));
            v
        }
        Menu::Small(h) => vec![i(g::WINDOW, tr("Open"), Act::Window(*h)), None, i(g::CLOSE, tr("Close"), Act::CloseWindow(*h))],
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let open = t.is_some_and(|t| !t.windows.is_empty());
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if t.is_some_and(|t| t.windows.len() > 1) {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                let many = t.is_some_and(|t| t.windows.len() > 1);
                v.push(i(g::CLOSE, if many { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(rancor_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false, keys: String::new() };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Live(l) => {
            let mut v = vec![];
            if let Some(l) = *l {
                match (l, &st.track, &st.timer) {
                    (Live::Music, Some(t), _) => {
                        v.push(i(if t.playing { g::PAUSE } else { g::PLAY }, if t.playing { tr("Pause") } else { tr("Play") }, Act::Media(rancor_platform::media::Cmd::Toggle)))
                    }
                    (Live::Timer, _, Some(t)) => {
                        v.push(i(if t.paused.is_some() { g::PLAY } else { g::PAUSE }, if t.paused.is_some() { tr("Resume") } else { tr("Pause") }, Act::TimerPause));
                        v.push(i(g::CLOSE, tr("End"), Act::TimerStop));
                    }
                    _ => {}
                }
                v.push(i(g::HIDE, tr("Hide until it is over"), Act::Hush(l)));
                v.push(None);
            }
            v.push(i(g::SETTINGS, tr("Island settings…"), Act::Open(What::Settings(Page::Island))));
            v
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Rancor"), Act::Open(What::Update)), None];
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::SPEED, tr("Activity Monitor"), Act::Open(What::Activity)),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::Tray(pid) => vec![bad(g::STOP, tr("End task"), Act::EndProcess(*pid))],
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
            ];
            if st.cfg.share.on {
                v.push(i(g::PHONE, tr("Send to the phone"), Act::Share(crate::share::Hand::Kept(*id))));
            }
            v.push(None);
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

/// Pictures for the lines nearly every program has.
fn sign(label: &str) -> char {
    match label {
        "New" | "New tab" | "New window" | "New file" | "New terminal" => g::ADD,
        "Open…" | "Open" => g::OPEN,
        "New folder" => g::FOLDER,
        "Save" | "Save as…" | "Save the page…" => g::SAVE,
        "Print…" => g::PRINT,
        "Undo" => g::UNDO,
        "Redo" => g::REDO,
        "Cut" => g::CUT,
        "Copy" | "Copy as path" => g::COPY,
        "Paste" => g::PASTE,
        "Select all" => g::ALL,
        "Find…" | "Actual size" | "Search" => g::SEARCH,
        "What you copied" => g::STASH,
        "Emoji and symbols" => g::SMILE,
        "Zoom in" | "Larger" => g::LARGER,
        "Zoom out" | "Smaller" => g::SMALLER,
        "Reload" => g::RESTART,
        "Full screen" => g::FULL,
        "Settings" => g::SETTINGS,
        "Rename" => g::EDIT,
        "Move to Recycle Bin" => g::DELETE,
        "Properties" => g::INFO,
        "Quick Look" => '\u{E890}',
        l if l.starts_with("Close the ") => g::CLOSE,
        _ => BLANK,
    }
}

/// How far down the middle of a line is, in a menu of nothing but lines.
pub fn middle_of(st: &State, line: usize) -> f32 {
    7.0 + (line as f32 + 0.5) * row(st)
}
fn keys(sh: &Shared, k: &str) -> f32 {
    if k.is_empty() {
        0.0
    } else {
        sh.measure(k, 12.0, 400, None).0 + 30.0
    }
}
pub fn size(st: &State, sh: &Shared, m: &Menu) -> (f32, f32) {
    let v = items(st, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 + keys(sh, &i.keys) - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0, v.iter().map(|i| i.as_ref().map_or(GAP, |i| if i.glyph == HEAD { HIGH } else { row(st) })).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        if i.glyph == HEAD {
            let r = a.cut_top(HIGH);
            ui.text(&i.label, rect(r.x + 11.0, r.y + 3.0, r.w - 22.0, r.h - 3.0), 11.5, 600, c.faint);
            continue;
        }
        let r = a.cut_top(row(ui.st));
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        let deeper = matches!(i.act, Act::Sub(_));
        // What cannot be chosen now is there to be seen, not to be pointed at.
        let off = matches!((m, &i.act), (Menu::Real(..) | Menu::Further(..), Act::None));
        let lit = matches!((&i.act, &ui.st.lit.1), (Act::Sub(a), Some(b)) if a == b);
        if lit {
            ui.p.fill(r, 11.0, c.glow);
        }
        if !off {
            let s = ui.spot(r, &i.label, 11.0, i.act);
            if lit {
                s.glow = None;
            }
        }
        let mut q = r.inset(11.0, 0.0);
        let col = if off {
            c.faint
        } else if i.bad {
            c.bad
        } else {
            c.text
        };
        let sign = q.cut_left(16.0);
        if i.glyph != BLANK {
            ui.p.icon(i.glyph, sign, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        if deeper {
            ui.p.icon(g::RIGHT, q.cut_right(10.0), 10.0, c.faint);
        }
        if !i.keys.is_empty() {
            ui.right(&i.keys, q, 12.0, 400, c.faint);
        }
        ui.text(&i.label, q, 13.0, 400, col);
    }
}
