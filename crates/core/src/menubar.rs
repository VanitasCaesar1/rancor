//! What stands in the menu bar for a program. Old programs have menus that Windows shows to everybody, and those are
//! taken as they are. The others draw their own and tell nobody, so for them there are the keys they are known to answer to.
use std::sync::OnceLock;

/// What a known line does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// These keys, such as `Ctrl+Shift+T`.
    Keys(&'static str),
    /// Show what was copied.
    Clips,
    Close,
}
pub type Known = (&'static str, Does);
/// One menu: its name, and its lines with gaps between groups.
pub struct Page {
    pub name: &'static str,
    pub lines: Vec<Option<Known>>,
}
struct App {
    names: Vec<&'static str>,
    pages: Vec<Page>,
}

fn table() -> &'static [App] {
    static T: OnceLock<Vec<App>> = OnceLock::new();
    T.get_or_init(|| {
        let mut all: Vec<App> = vec![];
        for l in include_str!("menus.txt").lines().map(str::trim) {
            if let Some(names) = l.strip_prefix("@ ") {
                all.push(App { names: names.split(' ').collect(), pages: vec![] });
                continue;
            }
            let Some(app) = all.last_mut() else { continue };
            if let Some(name) = l.strip_prefix("= ") {
                app.pages.push(Page { name, lines: vec![] });
            } else if let Some(p) = app.pages.last_mut() {
                if l == "-" {
                    p.lines.push(None);
                } else if let Some((label, does)) = l.split_once(" | ") {
                    let does = match does {
                        "!clips" => Does::Clips,
                        "!close" => Does::Close,
                        k => Does::Keys(k),
                    };
                    p.lines.push(Some((label, does)));
                }
            }
        }
        all
    })
}

/// The menus of a program, by what Windows calls it and by its file.
pub fn of(id: &str, target: &str) -> Vec<&'static Page> {
    let stem = |s: &str| {
        let f = s.rsplit(['\\', '/']).next().unwrap_or(s).to_lowercase();
        f.strip_suffix(".exe").unwrap_or(&f).replace(' ', "_")
    };
    // The name of a package goes on after `_`.
    let (id, by_id, by_file) = (id.to_lowercase(), stem(id), stem(target));
    let fits = |n: &&str| if n.contains('.') { id == **n || id.starts_with(&format!("{n}_")) } else { by_id == **n || by_file == **n };
    let common = &table()[0];
    let app = table()[1..].iter().find(|a| a.names.iter().any(fits)).unwrap_or(common);
    // One without lines is as everywhere.
    app.pages.iter().map(|p| if p.lines.is_empty() { common.pages.iter().find(|c| c.name == p.name).unwrap_or(p) } else { p }).collect()
}

/// The numbers Windows has for these keys: those that are held, and the one that is pressed.
pub fn keys(s: &str) -> Option<(Vec<u16>, u16)> {
    let mut parts: Vec<&str> = s.split('+').collect();
    let last = parts.pop()?;
    let with = parts
        .into_iter()
        .map(|p| {
            Some(match p {
                "Ctrl" => 0x11,
                "Shift" => 0x10,
                "Alt" => 0x12,
                "Win" => 0x5b,
                _ => return None,
            })
        })
        .collect::<Option<Vec<u16>>>()?;
    let mut c = last.chars();
    let key = match (c.next()?, c.next()) {
        (c @ ('A'..='Z' | '0'..='9'), None) => c as u16,
        (',', None) => 0xbc,
        ('.', None) => 0xbe,
        ('/', None) => 0xbf,
        ('`', None) => 0xc0,
        ('F', Some('0'..='9')) => 0x6f + last[1..].parse::<u16>().ok().filter(|n| (1..=24).contains(n))?,
        _ => match last {
            "Plus" => 0xbb,
            "Minus" => 0xbd,
            "Tab" => 0x09,
            "Enter" => 0x0d,
            "Escape" => 0x1b,
            "Space" => 0x20,
            "PageUp" => 0x21,
            "PageDown" => 0x22,
            "End" => 0x23,
            "Home" => 0x24,
            "Left" => 0x25,
            "Up" => 0x26,
            "Right" => 0x27,
            "Down" => 0x28,
            "Delete" => 0x2e,
            _ => return None,
        },
    };
    Some((with, key))
}
/// How they are written in a menu.
pub fn shown(s: &str) -> String {
    let one = |p: &str| match p {
        "Shift" => "⇧".to_string(),
        "Plus" => "+".into(),
        "Minus" => "−".into(),
        "Left" => "←".into(),
        "Right" => "→".into(),
        "Up" => "↑".into(),
        "Down" => "↓".into(),
        "Escape" => "Esc".into(),
        "Delete" => "Del".into(),
        "PageUp" => "PgUp".into(),
        "PageDown" => "PgDn".into(),
        p => p.into(),
    };
    s.split('+').map(one).collect::<Vec<_>>().join(" ")
}

/// A line in the menu of a program, as it says itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub label: String,
    pub keys: String,
    pub tick: bool,
    /// It cannot be chosen now.
    pub off: bool,
    /// There is another menu behind it, with this handle.
    pub more: Option<isize>,
}
/// The text of an entry the way Windows keeps it: with a mark before the letter for the keyboard, and the keys after a tab.
pub fn text(raw: &str) -> (String, String) {
    let (label, keys) = raw.split_once('\t').unwrap_or((raw, ""));
    let mut out = String::new();
    let mut c = label.chars().peekable();
    while let Some(x) = c.next() {
        if x == '&' {
            // Two of them are one that is meant.
            if c.peek() == Some(&'&') {
                out.push(c.next().unwrap());
            }
        } else {
            out.push(x);
        }
    }
    // Some put the letter in brackets behind it: "Datei(&D)" in languages without Latin letters.
    if let (Some(i), true) = (out.rfind('('), label.contains("(&")) {
        if out[i..].chars().count() == 3 && out.ends_with(')') {
            out.truncate(i);
        }
    }
    (out.trim().into(), keys.trim().split('+').map(|k| if k == "Shift" { "⇧" } else { k }).collect::<Vec<_>>().join(" ").trim().into())
}
/// Lines in order: without empty groups, and with nothing but one gap between two of them.
pub fn tidy(v: Vec<Option<Line>>) -> Vec<Option<(usize, Line)>> {
    let mut out: Vec<Option<(usize, Line)>> = vec![];
    for (i, l) in v.into_iter().enumerate() {
        match l {
            Some(l) => out.push(Some((i, l))),
            None if matches!(out.last(), Some(Some(_))) => out.push(None),
            None => {}
        }
    }
    if matches!(out.last(), Some(None)) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_line_can_be_pressed_and_read() {
        assert!(table().len() > 10);
        for a in table() {
            for p in &a.pages {
                assert!(crate::i18n::known(p.name), "{}", p.name);
                assert!(a.names != ["*"] || !p.lines.is_empty());
                assert!(!matches!(p.lines.last(), Some(None)), "{} {}", a.names[0], p.name);
                for (label, does) in p.lines.iter().flatten() {
                    assert!(crate::i18n::known(label), "{label}");
                    if let Does::Keys(k) = does {
                        assert!(keys(k).is_some(), "{k}");
                    }
                }
            }
        }
    }
    #[test]
    fn programs_are_known_by_their_file_or_package() {
        let names = |id: &str, t: &str| of(id, t).iter().map(|p| p.name).collect::<Vec<_>>();
        assert!(names("Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe").contains(&"Bookmarks"));
        assert!(names("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "").contains(&"Shell"));
        assert!(names("Rancor.Files", "").contains(&"Go"));
        assert!(names("x", r"C:\VS\Code - Insiders.exe").contains(&"Terminal"));
        assert_eq!(names("something", r"D:\else.exe"), ["File", "Edit", "View"]);
        // Never one that only begins the same.
        assert_eq!(names("x", r"D:\codeblocks.exe"), ["File", "Edit", "View"]);
        assert!(!of("chrome", "").iter().any(|p| p.lines.is_empty()));
    }
    #[test]
    fn keys_have_their_numbers() {
        assert_eq!(keys("Ctrl+Shift+T"), Some((vec![0x11, 0x10], 0x54)));
        assert_eq!(keys("F12"), Some((vec![], 0x7b)));
        assert_eq!(keys("Alt+Left"), Some((vec![0x12], 0x25)));
        assert_eq!(keys("Ctrl+F"), Some((vec![0x11], 0x46)));
        assert_eq!(keys("Hyper+F"), None);
        assert_eq!(keys("F99"), None);
        assert_eq!(shown("Ctrl+Shift+Plus"), "Ctrl ⇧ +");
    }
    #[test]
    fn texts_as_windows_keeps_them() {
        assert_eq!(text("&Open...\tCtrl+O"), ("Open...".into(), "Ctrl O".into()));
        assert_eq!(text("Save && quit"), ("Save & quit".into(), String::new()));
        assert_eq!(text("ファイル(&F)"), ("ファイル".into(), String::new()));
        assert_eq!(text("Copy (as text)"), ("Copy (as text)".into(), String::new()));
    }
    #[test]
    fn gaps_only_between_lines() {
        let l = |s: &str| Some(Line { label: s.into(), keys: String::new(), tick: false, off: false, more: None });
        let v = tidy(vec![None, l("a"), None, None, l("b"), None]);
        assert_eq!(v.iter().map(|x| x.as_ref().map(|x| x.0)).collect::<Vec<_>>(), [Some(1), None, Some(4)]);
    }
}
