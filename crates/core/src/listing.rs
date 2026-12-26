//! What a folder shows: kinds of files, their order, where each one is drawn and which are chosen.
use crate::date::{self, Date, DAY};
use crate::i18n::tr;
use crate::{rect, Rect};
use std::cmp::Ordering;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Folder,
    App,
    Link,
    Image,
    Video,
    Audio,
    Pdf,
    Markdown,
    Text,
    Code,
    Document,
    Sheet,
    Slides,
    Archive,
    Font,
    Disk,
    Other,
}

pub fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// What a file will be called once a browser has got all of it; `None` for one that is complete.
pub fn finished(name: &str) -> Option<&str> {
    let base = &name[..name.rfind('.')?];
    match extension(name).as_str() {
        "crdownload" | "opdownload" | "partial" | "download" => Some(base),
        // Firefox puts some letters in front: `a1B2c3D4.report.pdf.part`.
        "part" => Some(match base.split_once('.') {
            Some((mark, rest)) if mark.len() == 8 && rest.contains('.') && mark.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) => rest,
            _ => base,
        }),
        _ => None,
    }
    .filter(|b| !b.is_empty())
}

impl Kind {
    pub fn of(name: &str, folder: bool) -> Kind {
        if folder {
            return Kind::Folder;
        }
        match extension(name).as_str() {
            "exe" | "msi" | "bat" | "cmd" | "com" | "appx" | "msix" | "msixbundle" => Kind::App,
            "lnk" | "url" => Kind::Link,
            "png" | "jpg" | "jpeg" | "jpe" | "jfif" | "gif" | "bmp" | "webp" | "heic" | "heif" | "avif" | "tif" | "tiff" | "ico" | "svg" | "dng" | "cr2" | "nef" | "arw" | "jxl" => Kind::Image,
            "mp4" | "mov" | "mkv" | "avi" | "webm" | "wmv" | "m4v" | "mpg" | "mpeg" | "3gp" => Kind::Video,
            "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wma" | "aiff" | "mid" => Kind::Audio,
            "pdf" => Kind::Pdf,
            "md" | "markdown" | "mdx" => Kind::Markdown,
            "txt" | "log" | "ini" | "cfg" | "conf" | "csv" | "tsv" | "srt" | "vtt" | "ics" | "env" | "gitignore" | "nfo" | "lrc" => Kind::Text,
            "rs" | "js" | "ts" | "tsx" | "jsx" | "mjs" | "cjs" | "json" | "jsonc" | "toml" | "yaml" | "yml" | "html" | "htm" | "css" | "scss" | "py" | "go" | "c" | "h" | "cpp" | "hpp" | "cc"
            | "cs" | "java" | "kt" | "swift" | "rb" | "php" | "lua" | "sh" | "bash" | "ps1" | "psm1" | "sql" | "xml" | "vue" | "svelte" | "zig" | "dart" | "r" | "pl" | "ex" | "exs" | "hs" | "clj"
            | "lock" | "gradle" | "reg" | "iss" | "glsl" | "hlsl" | "wgsl" | "patch" | "diff" => Kind::Code,
            "doc" | "docx" | "odt" | "rtf" | "pages" | "epub" => Kind::Document,
            "xls" | "xlsx" | "xlsm" | "ods" | "numbers" => Kind::Sheet,
            "ppt" | "pptx" | "odp" | "key" => Kind::Slides,
            "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" | "jar" => Kind::Archive,
            "ttf" | "otf" | "ttc" | "woff" | "woff2" => Kind::Font,
            "iso" | "vhd" | "vhdx" | "img" | "dmg" => Kind::Disk,
            _ => Kind::Other,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Folder => tr("Folder"),
            Kind::App => tr("Program"),
            Kind::Link => tr("Shortcut"),
            Kind::Image => tr("Image"),
            Kind::Video => tr("Video"),
            Kind::Audio => tr("Audio"),
            Kind::Pdf => tr("PDF document"),
            Kind::Markdown => tr("Markdown document"),
            Kind::Text => tr("Plain text"),
            Kind::Code => tr("Source code"),
            Kind::Document => tr("Document"),
            Kind::Sheet => tr("Spreadsheet"),
            Kind::Slides => tr("Presentation"),
            Kind::Archive => tr("Archive"),
            Kind::Font => tr("Font"),
            Kind::Disk => tr("Disk image"),
            Kind::Other => tr("File"),
        }
    }
    /// Windows can make a picture of what is in it.
    pub fn pictured(self) -> bool {
        matches!(self, Kind::Image | Kind::Video | Kind::Audio | Kind::Pdf | Kind::Document | Kind::Sheet | Kind::Slides | Kind::Font)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub path: String,
    pub kind: Kind,
    pub size: u64,
    /// Local seconds.
    pub modified: i64,
    /// When it came here.
    pub added: i64,
    pub hidden: bool,
    /// Where something in the bin came from, or the folder of something that was found.
    pub from: Option<String>,
}
impl Item {
    pub fn folder(&self) -> bool {
        self.kind == Kind::Folder
    }
    /// The name people know it by.
    pub fn shown(&self) -> &str {
        if self.kind == Kind::Link {
            &self.name[..self.name.rfind('.').unwrap_or(self.name.len())]
        } else {
            &self.name
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Name,
    Date,
    Size,
    Kind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub by: By,
    /// The biggest, the newest or the last of the alphabet first.
    pub down: bool,
}
impl Order {
    /// Choosing the same again turns it round; dates and sizes begin with the biggest.
    pub fn choose(self, by: By) -> Order {
        Order { by, down: if self.by == by { !self.down } else { matches!(by, By::Date | By::Size) } }
    }
}

/// As people sort: capitals do not matter and `2` comes before `10`.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let number = |i: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = i.next_if(|c| c.is_ascii_digit()) {
                        if c != '0' || !s.is_empty() {
                            s.push(c);
                        }
                    }
                    s
                };
                let (n, m) = (number(&mut x), number(&mut y));
                match n.len().cmp(&m.len()).then_with(|| n.cmp(&m)) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
            (Some(p), Some(q)) => {
                match p.to_lowercase().cmp(q.to_lowercase()) {
                    Ordering::Equal => {}
                    o => return o,
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Folders always come first, whatever the order.
pub fn sort(items: &mut [Item], o: Order) {
    items.sort_by(|a, b| {
        let by = match o.by {
            By::Name => natural(a.shown(), b.shown()),
            By::Date => a.modified.cmp(&b.modified),
            By::Size => a.size.cmp(&b.size),
            By::Kind => a.kind.cmp(&b.kind).then_with(|| extension(&a.name).cmp(&extension(&b.name))),
        };
        b.folder().cmp(&a.folder()).then(if o.down { by.reverse() } else { by }).then_with(|| natural(&a.name, &b.name))
    });
}

/// Where things are in a view of rows and columns; a list has one column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub cols: usize,
    pub cell: (f32, f32),
    /// Left and top margins.
    pub pad: (f32, f32),
    /// Between columns.
    pub gap: f32,
    pub n: usize,
}
impl Grid {
    /// As many columns as fit, spread over the whole width.
    pub fn icons(w: f32, n: usize, cell: (f32, f32)) -> Grid {
        const SIDE: f32 = 14.0;
        let free = (w - 2.0 * SIDE).max(cell.0);
        let cols = ((free / cell.0) as usize).max(1);
        Grid { cols, cell, pad: (SIDE, 10.0), gap: ((free - cols as f32 * cell.0) / cols as f32).max(0.0), n }
    }
    pub fn list(w: f32, n: usize, row: f32) -> Grid {
        Grid { cols: 1, cell: (w - 20.0, row), pad: (10.0, 4.0), gap: 0.0, n }
    }
    pub fn of(&self, i: usize) -> Rect {
        let (c, r) = (i % self.cols, i / self.cols);
        rect(self.pad.0 + self.gap / 2.0 + c as f32 * (self.cell.0 + self.gap), self.pad.1 + r as f32 * self.cell.1, self.cell.0, self.cell.1)
    }
    pub fn height(&self) -> f32 {
        self.pad.1 * 2.0 + self.n.div_ceil(self.cols) as f32 * self.cell.1
    }
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        let r = ((y - self.pad.1) / self.cell.1).floor();
        let c = ((x - self.pad.0) / (self.cell.0 + self.gap)).floor();
        if r < 0.0 || c < 0.0 || c as usize >= self.cols {
            return None;
        }
        Some(r as usize * self.cols + c as usize).filter(|i| *i < self.n && self.of(*i).contains(x, y))
    }
    /// What there is between two heights.
    pub fn between(&self, y0: f32, y1: f32) -> std::ops::Range<usize> {
        let row = |y: f32| ((y - self.pad.1) / self.cell.1).floor().max(0.0) as usize;
        let from = (row(y0) * self.cols).min(self.n);
        from..((row(y1) + 1) * self.cols).min(self.n).max(from)
    }
    /// What a rubber band touches; only the middle of a cell counts, as that is where the picture is.
    pub fn touched(&self, band: Rect) -> Vec<usize> {
        let i = if self.cols > 1 { (self.cell.0 * 0.18, self.cell.1 * 0.08) } else { (0.0, 1.0) };
        self.between(band.y, band.bottom())
            .filter(|n| {
                let r = self.of(*n).inset(i.0, i.1);
                r.x < band.right() && band.x < r.right() && r.y < band.bottom() && band.y < r.bottom()
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
    First,
    Last,
    /// A page, in rows.
    Page(i32),
}

/// Which things are chosen. `lead` is the one the keyboard is at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picks {
    pub set: BTreeSet<usize>,
    pub lead: Option<usize>,
    anchor: Option<usize>,
}
impl Picks {
    pub fn one(i: usize) -> Picks {
        Picks { set: [i].into(), lead: Some(i), anchor: Some(i) }
    }
    pub fn many(v: impl IntoIterator<Item = usize>) -> Picks {
        let set: BTreeSet<usize> = v.into_iter().collect();
        Picks { lead: set.first().copied(), anchor: set.first().copied(), set }
    }
    pub fn has(&self, i: usize) -> bool {
        self.set.contains(&i)
    }
    /// Take it in, or leave it out.
    pub fn flip(&mut self, i: usize) {
        if !self.set.remove(&i) {
            self.set.insert(i);
        }
        (self.lead, self.anchor) = (Some(i), Some(i));
    }
    /// Everything from the first one chosen up to here.
    pub fn reach(&mut self, i: usize) {
        let a = self.anchor.unwrap_or(i);
        *self = Picks { set: (a.min(i)..=a.max(i)).collect(), lead: Some(i), anchor: Some(a) };
    }
    pub fn step(&mut self, s: Step, g: &Grid, more: bool) {
        if g.n == 0 {
            return;
        }
        let last = g.n - 1;
        let to = match (self.lead, s) {
            (_, Step::First) => 0,
            (_, Step::Last) => last,
            (None, Step::Left | Step::Up) => last,
            (None, _) => 0,
            (Some(i), Step::Left) => i.saturating_sub(1),
            (Some(i), Step::Right) => (i + 1).min(last),
            (Some(i), Step::Up) => i.checked_sub(g.cols).unwrap_or(i),
            // The last row may be too short for the way straight down.
            (Some(i), Step::Down) if i + g.cols > last && i / g.cols < last / g.cols => last,
            (Some(i), Step::Down) => Some(i + g.cols).filter(|n| *n <= last).unwrap_or(i),
            (Some(i), Step::Page(rows)) => {
                let col = i % g.cols;
                let row = (i / g.cols) as i64 + rows as i64;
                (row.clamp(0, (last / g.cols) as i64) as usize * g.cols + col).min(last)
            }
        };
        if more {
            self.reach(to);
        } else {
            *self = Picks::one(to);
        }
    }
}

/// The next thing whose name begins with what was typed, starting at `from`.
pub fn typed(items: &[Item], from: usize, s: &str) -> Option<usize> {
    let s = s.to_lowercase();
    let n = items.len();
    (0..n).map(|k| (from + k) % n).find(|i| items[*i].shown().to_lowercase().starts_with(&s))
}

/// `name`, `name 2`, `name 3`: the first that is not taken.
pub fn free_name(stem: &str, ext: &str, taken: impl Fn(&str) -> bool) -> String {
    let end = if ext.is_empty() { String::new() } else { format!(".{ext}") };
    (1..).map(|i| if i == 1 { format!("{stem}{end}") } else { format!("{stem} {i}{end}") }).find(|n| !taken(n)).unwrap()
}
/// Windows would not take a name with one of these in it.
pub fn allowed(name: &str) -> bool {
    let bare = name.split('.').next().unwrap_or("").to_uppercase();
    let device = matches!(bare.as_str(), "CON" | "PRN" | "AUX" | "NUL") || ((bare.starts_with("COM") || bare.starts_with("LPT")) && bare.len() == 4 && bare.ends_with(|c: char| c.is_ascii_digit()));
    !name.trim().is_empty() && !device && !name.ends_with(['.', ' ']) && !name.chars().any(|c| c < ' ' || r#"<>:"/\|?*"#.contains(c))
}

/// Each folder on the way to a path, with its own path.
pub fn crumbs(path: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let (root, rest): (String, &str) = match path.strip_prefix(r"\\") {
        // A share is one step: its server alone is no folder.
        Some(p) => {
            let end = p.match_indices('\\').nth(1).map_or(p.len(), |i| i.0);
            (format!(r"\\{}", &p[..end]), &p[end..])
        }
        None => {
            let (a, b) = path.split_at(path.find('\\').map_or(path.len(), |i| i + 1));
            (a.into(), b)
        }
    };
    if !root.is_empty() {
        out.push((root.trim_end_matches('\\').to_string(), root.clone()));
    }
    let mut at = root;
    for part in rest.split('\\').filter(|p| !p.is_empty()) {
        if !at.ends_with('\\') {
            at.push('\\');
        }
        at.push_str(part);
        out.push((part.into(), at.clone()));
    }
    out
}

/// `Today, 14:03`, `Yesterday, 9:12`, `3 Dec, 9:12`, `3 Dec 2024`.
/// The folders on the way to `dir`, itself included. It begins at the nearest of the known ones, or at the disk.
pub fn between<'a>(known: impl Iterator<Item = &'a str>, dir: &str) -> Vec<String> {
    let low = dir.trim_end_matches('\\').to_lowercase();
    let all: Vec<String> = crumbs(dir).into_iter().map(|c| c.1).collect();
    let from = known
        .map(|k| k.trim_end_matches('\\').to_lowercase())
        .filter(|k| low == *k || low.starts_with(&format!("{k}\\")))
        .map(|k| k.matches('\\').count())
        // Of two on the way the one that is further along; the folder itself counts as well.
        .max()
        .and_then(|n| all.iter().position(|a| a.trim_end_matches('\\').matches('\\').count() == n));
    all[from.unwrap_or(0).min(all.len().saturating_sub(1))..].to_vec()
}

pub fn when(secs: i64, now: i64, h24: bool) -> String {
    if secs <= 0 {
        return "—".into();
    }
    let (d, today) = (Date::of(secs), Date::of(now));
    let time = date::clock(date::minutes(secs), h24);
    match today.days() - d.days() {
        0 => format!("{}, {time}", tr("Today")),
        1 => format!("{}, {time}", tr("Yesterday")),
        _ if d.y == today.y && secs < now + DAY => format!("{} {}, {time}", d.d, crate::i18n::month_short(d.m)),
        _ => format!("{} {} {}", d.d, crate::i18n::month_short(d.m), d.y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(name: &str, folder: bool, size: u64) -> Item {
        Item { name: name.into(), path: format!(r"C:\x\{name}"), kind: Kind::of(name, folder), size, modified: size as i64, added: size as i64, hidden: false, from: None }
    }
    fn names(v: &[Item]) -> Vec<&str> {
        v.iter().map(|i| i.name.as_str()).collect()
    }
    #[test]
    fn the_way_to_a_folder() {
        let known = [r"C:\Users\Me", r"C:\Users\Me\Documents"];
        let way = |d: &str| between(known.into_iter(), d);
        assert_eq!(way(r"C:\Users\Me\documents\Work\2026"), [r"C:\Users\Me\documents", r"C:\Users\Me\documents\Work", r"C:\Users\Me\documents\Work\2026"]);
        assert_eq!(way(r"C:\Users\Me\Documents"), [r"C:\Users\Me\Documents"]);
        assert_eq!(way(r"C:\Users\Me\Documents 2"), [r"C:\Users\Me", r"C:\Users\Me\Documents 2"]);
        assert_eq!(way(r"D:\a"), [r"D:\", r"D:\a"]);
        assert_eq!(way(r"D:\"), [r"D:\"]);
        assert_eq!(way(r"\\pc\share\x"), [r"\\pc\share", r"\\pc\share\x"]);
    }
    #[test]
    fn people_sort_numbers_by_value() {
        let mut v = vec![item("img10.png", false, 1), item("IMG2.png", false, 5), item("b", true, 0), item("img002.png", false, 3), item("A", true, 0)];
        sort(&mut v, Order { by: By::Name, down: false });
        assert_eq!(names(&v), ["A", "b", "IMG2.png", "img002.png", "img10.png"]);
        sort(&mut v, Order { by: By::Size, down: true });
        assert_eq!(names(&v), ["A", "b", "IMG2.png", "img002.png", "img10.png"]);
        assert_eq!(natural("a", "a"), Ordering::Equal);
        assert_eq!(natural("99999999999999999999999", "100000000000000000000000"), Ordering::Less);
        assert_eq!(Order { by: By::Name, down: false }.choose(By::Size), Order { by: By::Size, down: true });
        assert!(Order { by: By::Name, down: false }.choose(By::Name).down);
    }
    #[test]
    fn kinds() {
        assert_eq!(Kind::of("a.PNG", false), Kind::Image);
        assert_eq!(Kind::of("a.png", true), Kind::Folder);
        assert_eq!(Kind::of(".gitignore", false), Kind::Other);
        assert_eq!(Kind::of("README.md", false), Kind::Markdown);
        assert_eq!(item("Notes.lnk", false, 0).shown(), "Notes");
        assert_eq!(item("a.txt", false, 0).shown(), "a.txt");
    }
    #[test]
    fn the_grid_finds_what_it_draws() {
        let g = Grid::icons(700.0, 23, (112.0, 120.0));
        assert_eq!(g.cols, 6);
        for i in 0..23 {
            let r = g.of(i);
            assert_eq!(g.at(r.cx(), r.cy()), Some(i));
            assert!(r.right() <= 700.0);
        }
        assert_eq!(g.at(g.of(4).cx(), g.of(22).cy()), Some(22));
        assert_eq!(g.at(g.of(5).cx(), g.of(22).cy()), None);
        assert_eq!(g.between(0.0, 10.0), 0..6);
        assert_eq!(g.between(9000.0, 9100.0), 23..23);
        assert_eq!(g.touched(rect(0.0, 0.0, g.of(1).cx(), 60.0)), [0, 1]);
        assert_eq!(g.touched(rect(0.0, 0.0, 2.0, 2.0)), Vec::<usize>::new());
        let l = Grid::list(700.0, 3, 28.0);
        assert_eq!(l.at(30.0, 4.0 + 28.0 * 2.0 + 1.0), Some(2));
        assert_eq!(Grid::icons(10.0, 0, (112.0, 120.0)).cols, 1);
    }
    #[test]
    fn choosing() {
        let g = Grid::icons(700.0, 8, (112.0, 120.0));
        let mut p = Picks::default();
        p.step(Step::Down, &g, false);
        assert_eq!(p, Picks::one(0));
        p.step(Step::Down, &g, false);
        assert_eq!(p.lead, Some(6));
        p.step(Step::Left, &g, false);
        p.step(Step::Down, &g, false);
        // Nothing is straight below the sixth, but there is a row.
        assert_eq!(p.lead, Some(7));
        p.step(Step::Up, &g, true);
        assert_eq!(p.set.iter().copied().collect::<Vec<_>>(), (1..=7).collect::<Vec<_>>());
        p.reach(7);
        assert_eq!(p.set.len(), 1);
        p.flip(3);
        p.flip(7);
        assert_eq!(p.set, [3].into());
        p.step(Step::Page(-9), &g, false);
        assert_eq!(p.lead, Some(1));
        Picks::default().step(Step::Right, &Grid { n: 0, ..g }, false);
    }
    #[test]
    fn typing_goes_round() {
        let v = vec![item("Alpha", true, 0), item("beta.txt", false, 0), item("Bravo", false, 0)];
        assert_eq!(typed(&v, 0, "b"), Some(1));
        assert_eq!(typed(&v, 2, "b"), Some(2));
        assert_eq!(typed(&v, 2, "al"), Some(0));
        assert_eq!(typed(&v, 0, "z"), None);
        assert_eq!(typed(&[], 0, "z"), None);
    }
    #[test]
    fn names_for_new_things() {
        let have = ["a", "a 2", "b.zip"];
        assert_eq!(free_name("a", "", |n| have.contains(&n)), "a 3");
        assert_eq!(free_name("b", "zip", |n| have.contains(&n)), "b 2.zip");
        for bad in ["", " ", "a/b", "a?", "CON", "com1.txt", "x.", "x "] {
            assert!(!allowed(bad), "{bad}");
        }
        for good in ["a", ".env", "Zażółć gęślą.txt", "console", "comet"] {
            assert!(allowed(good), "{good}");
        }
    }
    #[test]
    fn the_way_starts_at_a_known_place() {
        let v = |p: &str| crumbs(p).into_iter().map(|c| c.1).collect::<Vec<_>>();
        assert_eq!(v(r"C:\Users\Ann"), [r"C:\", r"C:\Users", r"C:\Users\Ann"]);
        assert_eq!(v(r"C:\"), [r"C:\"]);
        assert_eq!(v(r"\\nas\photos\2026\May"), [r"\\nas\photos", r"\\nas\photos\2026", r"\\nas\photos\2026\May"]);
        assert_eq!(crumbs(r"C:\a")[0].0, "C:");
    }
    #[test]
    fn dates() {
        let now = Date::new(2026, 12, 25).at(15 * 60);
        assert_eq!(when(now - 3600, now, true), "Today, 14:00");
        assert_eq!(when(now - DAY, now, true), "Yesterday, 15:00");
        assert_eq!(when(Date::new(2026, 3, 2).at(61), now, true), "2 Mar, 1:01");
        assert_eq!(when(Date::new(2024, 3, 2).at(61), now, true), "2 Mar 2024");
        assert_eq!(when(0, now, true), "—");
    }
}
#[cfg(test)]
mod downloads {
    #[test]
    fn what_a_download_will_be_called() {
        use super::finished;
        assert_eq!(finished("report.pdf.crdownload"), Some("report.pdf"));
        assert_eq!(finished("a1B2c3D4.report.pdf.part"), Some("report.pdf"));
        assert_eq!(finished("holidays.mp4.part"), Some("holidays.mp4"));
        assert_eq!((finished("report.pdf"), finished("notes"), finished(".part")), (None, None, None));
    }
}
