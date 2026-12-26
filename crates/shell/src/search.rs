//! What typing in Start finds.
use crate::state::*;
use crate::ui::g;
use crate::views::start::ROWS;
use rancor_core::i18n::tr;
use rancor_core::removal::Remove;
use rancor_core::snap::Mode;
use rancor_core::{calc, quickadd, search};

/// The score of searching the web, below everything on this computer.
const WEB: i32 = 40;

/// Pages of Windows settings people look for, with words they might type.
const PAGES: &[(&str, &str, char)] = &[
    ("Display", "ms-settings:display", g::SCREEN),
    ("Sound", "ms-settings:sound", g::SPEAKER),
    ("Bluetooth and devices", "ms-settings:bluetooth", g::BLUETOOTH),
    ("Wi-Fi", "ms-settings:network-wifi", g::WIFI[4]),
    ("Network and internet", "ms-settings:network", g::NETWORK),
    ("Wallpaper", "ms-settings:personalization-background", g::PICTURE),
    ("Colours", "ms-settings:personalization-colors", g::BRUSH),
    ("Installed apps", "ms-settings:appsfeatures", g::APPS),
    ("Default apps", "ms-settings:defaultapps", g::APPS),
    ("Startup apps", "ms-settings:startupapps", g::APPS),
    ("Windows Update", "ms-settings:windowsupdate", g::RESTART),
    ("Power and sleep", "ms-settings:powersleep", g::POWER),
    ("Storage", "ms-settings:storagesense", g::DISK),
    ("Mouse", "ms-settings:mousetouchpad", g::SETTINGS),
    ("Keyboard", "ms-settings:easeofaccess-keyboard", g::KEYBOARD),
    ("Language and region", "ms-settings:regionlanguage", g::GLOBE),
    ("Date and time", "ms-settings:dateandtime", g::CLOCK),
    ("Printers and scanners", "ms-settings:printers", g::FILE),
    ("Accounts", "ms-settings:yourinfo", g::PERSON),
    ("Privacy and security", "ms-settings:privacy", g::SHIELD),
    ("Windows Security", "windowsdefender:", g::SHIELD),
    ("Night light", "ms-settings:nightlight", g::NIGHT),
    ("Taskbar", "ms-settings:taskbar", g::APPS),
    ("About this PC", "ms-settings:about", g::INFO),
];

fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon, act, kind, more: vec![], score }
}

pub fn app_hit(st: &State, id: &str, score: i32) -> Hit {
    let key = st.cfg.bar.icons.get(id).cloned().unwrap_or(id.into());
    let game = id.starts_with("steam:");
    let mut h = hit(&st.app_name(id), "", IconRef::App(key), if game { tr("Game") } else { tr("App") }, Act::Launch(id.into()), score);
    h.more = more(st, id);
    h
}
/// Everything besides opening it. An open app comes forward when chosen, so another window has to be asked for.
fn more(st: &State, id: &str) -> Vec<(char, &'static str, Act)> {
    let mut v = vec![];
    if st.tasks.iter().any(|t| t.id == id && !t.windows.is_empty()) {
        v.push((g::NEW_WINDOW, tr("New window"), Act::NewWindow(id.into())));
    }
    v.extend(with_app(st, id).concat());
    v
}
/// How the Enter key is written.
pub const ENTER: &str = "↵";
/// The keys that do one of the actions of a result.
pub fn keys(glyph: char, act: &Act) -> &'static [&'static str] {
    match act {
        Act::Admin(_) => &["Ctrl", "Shift", ENTER],
        Act::NewWindow(_) => &["Shift", ENTER],
        Act::Copy(_) => &["Ctrl", "Shift", "C"],
        _ if glyph == g::FOLDER => &["Ctrl", ENTER],
        _ => &[],
    }
}
/// What these keys do with a result; `key` is what is held together with Ctrl and Shift.
pub fn by_keys(h: &Hit, ctrl: bool, shift: bool, key: &str) -> Option<Act> {
    let held: Vec<&str> = [(ctrl, "Ctrl"), (shift, "Shift"), (true, key)].iter().filter(|k| k.0).map(|k| k.1).collect();
    h.more.iter().find(|m| keys(m.0, &m.2) == held).map(|m| m.2.clone())
}
/// What choosing a result does, in a word.
pub fn verb(h: &Hit) -> &'static str {
    match h.act {
        Act::Copy(_) => tr("Copy"),
        Act::Timer(_) => tr("Start"),
        Act::Session(_) | Act::Layout(_) | Act::Focus | Act::ColorPicker => tr("Run"),
        _ => tr("Open"),
    }
}
/// A folder the way people think of it: from their own folder on, without the drive. The middle of a long way there is left
/// out, because the end of it tells more.
fn folder(dir: &str, home: &str) -> String {
    let Some(rest) = dir.strip_prefix(home).filter(|r| !home.is_empty() && r.starts_with('\\')) else { return dir.into() };
    let parts: Vec<&str> = rest[1..].split('\\').collect();
    match parts[..] {
        [first, .., a, b] if parts.len() > 4 => [first, "…", a, b].join(" › "),
        _ => parts.join(" › "),
    }
}
/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    let a = st.app(id);
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// What else can be done with an app: to run it, to have it at hand, to be rid of it.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 3] {
    let mut run = vec![];
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(place(st, id));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let mut v = vec![];
    let start = crate::views::start::pinned(st).iter().any(|p| p == id);
    v.push(if start { (g::UNPIN, tr("Unpin from Start"), Act::StartPin(id.into(), false)) } else { (g::PIN, tr("Pin to Start"), Act::StartPin(id.into(), true)) });
    let bar = st.pins().iter().any(|p| p == id);
    v.push(if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) });
    let gone = match st.app(id).map_or(&Remove::No, |a| &a.remove) {
        Remove::No => vec![],
        // Steam asks by itself, and the list of Windows has a button of its own.
        Remove::Steam(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Uninstall(id.into()))],
        Remove::List => vec![(g::DELETE, tr("Uninstall…"), Act::Url("ms-settings:appsfeatures".into()))],
        Remove::Package(_) | Remove::Entry(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.into()))))],
    };
    [run, v, gone]
}
/// After something was pinned or unpinned, with the results still on the screen.
pub fn pins_changed(st: &mut State) {
    let all: Vec<_> = st.results.iter().map(|h| if let Act::Launch(id) = &h.act { Some(more(st, id)) } else { None }).collect();
    for (h, new) in st.results.iter_mut().zip(all) {
        h.more = new.unwrap_or(std::mem::take(&mut h.more));
    }
}
pub fn file_hit(f: &rancor_platform::files::Hit) -> Hit {
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = folder(&dir, &std::env::var("USERPROFILE").unwrap_or_default());
    let mut h = hit(&f.name, &dir, IconRef::File(f.path.clone()), if f.folder { tr("Folder") } else { tr("File") }, Act::Url(f.path.clone()), 60);
    h.more = vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(f.path.clone())), (g::COPY, tr("Copy the path"), Act::Copy(f.path.clone()))];
    h
}

/// Everything that can be answered at once. Files arrive later, from `file_hit`.
pub fn results(st: &State, query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    let mut v = vec![];
    if let Some(x) = calc::eval(q) {
        let s = calc::show(x);
        v.push(hit(&s, q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1000));
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.len() > 1 && ["timer", "minutnik"].contains(&words[0].to_lowercase().as_str()) {
        if let Some(s) = quickadd::duration(&words[1..].join(" ")) {
            v.push(hit(&format!("{} {}", tr("Timer"), rancor_core::date::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 990));
        }
    }
    if let Some((name, url)) = search::shortcut(q) {
        v.push(hit(&format!("{}: {}", name, words[1..].join(" ")), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950));
    }
    for a in &st.apps {
        if let Some(s) = search::score(q, &a.name) {
            // Something already open or pinned is more likely to be meant.
            let known = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
            v.push(app_hit(st, &a.id, s + known));
        }
    }
    let commands: [(&'static str, char, Act); 16] = [
        ("Settings", g::SETTINGS, Act::Open(What::Settings(Page::General))),
        ("Lock", g::LOCK, Act::Session(Session::Lock)),
        ("Sleep", g::MOON, Act::Session(Session::Sleep)),
        ("Restart", g::RESTART, Act::Session(Session::Restart)),
        ("Shut down", g::POWER, Act::Session(Session::ShutDown)),
        ("Sign out", g::SIGN_OUT, Act::Session(Session::SignOut)),
        ("Focus", g::FOCUS, Act::Focus),
        ("Quick settings", g::SETTINGS, Act::Open(What::Quick(Quick::Main))),
        ("Screenshot", g::PICTURE, Act::Snap(Mode::Area)),
        ("Copy text from the screen", g::TEXT, Act::Snap(Mode::Text)),
        ("Clipboard", g::STASH, Act::Open(What::Clips)),
        ("Emoji and signs", g::SMILE, Act::Open(What::Emoji)),
        ("Colour picker", g::PICKER, Act::ColorPicker),
        ("Activity Monitor", g::SPEED, Act::Open(What::Activity)),
        ("Task Manager", g::SPEED, Act::Url("taskmgr.exe".into())),
        ("Weather", g::SUN, Act::Open(What::Weather)),
    ];
    for (name, glyph, act) in commands {
        if name == "Weather" && st.weather.is_none() {
            continue;
        }
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            v.push(hit(tr(name), rancor_core::APP, IconRef::Glyph(glyph), tr("Command"), act, s - 30));
        }
    }
    for (n, l) in st.layouts.iter().enumerate() {
        if let Some(s) = search::score(q, &l.name).max(search::score(q, tr("Layout")).map(|s| s - 20)) {
            v.push(hit(&l.name, tr("Window layout"), IconRef::Glyph(g::HALF[0]), tr("Command"), Act::Layout(n), s - 25));
        }
    }
    for (name, url, glyph) in PAGES {
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            v.push(hit(tr(name), tr("Windows settings"), IconRef::Glyph(*glyph), tr("Settings"), Act::Url(url.to_string()), s - 45));
        }
    }
    for w in &st.wins {
        if q.chars().count() >= 3 {
            if let Some(s) = search::score(q, &w.title).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                v.push(hit(&w.title, &format!("{} · {}", tr("Open window"), st.app_name(&id)), IconRef::App(id), tr("Open window"), Act::Window(w.hwnd), s - 70));
            }
        }
    }
    if let Some(u) = search::as_url(q) {
        v.push(hit(q, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), 940));
    }
    let e = st.cfg.search.engine;
    v.push(hit(&format!("{} “{q}”", tr("Search the web for")), e.name(), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(e.url(q)), WEB));
    sort(&mut v);
    v
}
pub fn sort(v: &mut Vec<Hit>) {
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
    // However much there is, the web stays within reach.
    if let Some(i) = v.iter().position(|h| h.score == WEB).filter(|i| *i >= ROWS) {
        let web = v.remove(i);
        v.insert(ROWS - 1, web);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = rancor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| rancor_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn the_obvious_answer_comes_first() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("timer 10"), "Timer 10m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "Search the web for “how tall is the eiffel tower”");
        assert!(results(&st, "  ").is_empty());
    }
    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| st.results[0].more.iter().any(|m| matches!(&m.2, Act::StartPin(id, x) if id == "notepad" && *x == on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.start_pins = Some(vec!["notepad".into()]);
        pins_changed(&mut st);
        assert!(can(&st, false) && !can(&st, true));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| h.more.is_empty()));
    }
    #[test]
    fn an_app_can_be_found_and_removed() {
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!([at, off].iter().all(|t| what(&st, "notepad").contains(t)));
        // Nothing goes without a question.
        assert!(with_app(&st, "notepad")[2].iter().all(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == "notepad")));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    #[test]
    fn the_keys_shown_are_the_keys_that_work() {
        let mut st = state();
        st.apps[0].target = r"C:\Notes\n.exe".into();
        let h = app_hit(&st, "notepad", 0);
        assert!(matches!(by_keys(&h, true, true, ENTER), Some(Act::Admin(_))));
        assert!(matches!(by_keys(&h, true, false, ENTER), Some(Act::Reveal(_))));
        // Not open, so there is no other window to ask for.
        assert!(by_keys(&h, false, true, ENTER).is_none() && by_keys(&h, false, false, ENTER).is_none());
        let f = file_hit(&rancor_platform::files::Hit { name: "a.txt".into(), path: r"D:\a.txt".into(), folder: false });
        assert!(matches!(by_keys(&f, true, true, "C"), Some(Act::Copy(_))) && matches!(by_keys(&f, true, false, ENTER), Some(Act::Reveal(_))));
    }
    #[test]
    fn files_do_not_push_the_web_out() {
        let st = state();
        let mut v = results(&st, "zzzz");
        v.extend((0..9).map(|i| file_hit(&rancor_platform::files::Hit { name: format!("zzzz{i}"), path: format!(r"D:\zzzz{i}"), folder: false })));
        sort(&mut v);
        assert_eq!((v.len(), v[ROWS - 1].score), (10, WEB));
    }
    #[test]
    fn folders_start_at_home() {
        let home = r"C:\Users\Ann";
        assert_eq!(folder(r"C:\Users\Ann\Documents\Work", home), "Documents › Work");
        assert_eq!(folder(r"C:\Users\Anna\Documents", home), r"C:\Users\Anna\Documents");
        assert_eq!(folder(r"C:\Users\Ann\a\b\c\d\e", home), "a › … › d › e");
        assert_eq!(folder(home, home), home);
        assert_eq!(folder(r"D:\x", ""), r"D:\x");
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    out.extend(s.split("tr(\"").skip(1).filter_map(|t| Some(t[..t.find("\")")?].to_string())));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().map(|p| p.0.to_string()).collect();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/src"), &mut all);
        all.retain(|t| !t.contains("\").skip"));
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !rancor_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn the_web_is_always_an_option() {
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
}
