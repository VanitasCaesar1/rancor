//! What a program wants to know when it asks for a file: read from the window Windows put up for it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wants {
    #[default]
    Open,
    Save,
    Folder,
}

/// One of the kinds of files the program offers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Type {
    pub label: String,
    /// `*.png`, in small letters. Empty: nobody knows, so everything is shown.
    pub masks: Vec<String>,
}
impl Type {
    /// `Pictures (*.png;*.jpg)`: what is in the last brackets, if it looks like that.
    pub fn read(label: &str) -> Type {
        let label = label.trim();
        let inside = label.rfind('(').and_then(|a| Some(&label[a + 1..a + label[a..].find(')')?]));
        // Programs that leave out the brackets sometimes have nothing but the masks.
        let list = inside.unwrap_or(label);
        let masks: Vec<String> = list.split([';', ',']).map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty()).collect();
        let good = !masks.is_empty() && masks.iter().all(|m| m.contains('*') && !m.contains(char::is_whitespace));
        let short = if good && inside.is_some() { label[..label.rfind('(').unwrap()].trim() } else { label };
        Type { label: if short.is_empty() { label } else { short }.to_string(), masks: if good { masks } else { vec![] } }
    }
    pub fn fits(&self, name: &str) -> bool {
        let n = name.to_lowercase();
        self.masks.is_empty() || self.masks.iter().any(|m| m == "*.*" || matches(m, &n))
    }
}
/// `*` is anything, `?` is one of anything.
fn matches(mask: &str, name: &str) -> bool {
    let (m, n): (Vec<char>, Vec<char>) = (mask.chars().collect(), name.chars().collect());
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < n.len() {
        match m.get(i) {
            Some('*') => {
                star = Some((i, j));
                i += 1;
            }
            Some(c) if *c == '?' || *c == n[j] => {
                i += 1;
                j += 1;
            }
            _ => match &mut star {
                Some((s, at)) => {
                    *at += 1;
                    i = *s + 1;
                    j = *at;
                }
                None => return false,
            },
        }
    }
    m[i..].iter().all(|c| *c == '*')
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// The window of Windows that stays, unseen, until there is an answer.
    pub window: isize,
    pub wants: Wants,
    pub many: bool,
    pub title: String,
    /// What is written on the button, without the mark for the keyboard.
    pub button: String,
    /// The name that is there already.
    pub name: String,
    pub folder: String,
    pub types: Vec<Type>,
    pub at: usize,
}
impl Ask {
    pub fn kind(&self) -> Option<&Type> {
        self.types.get(self.at)
    }
    pub fn shows(&self, name: &str, folder: bool) -> bool {
        folder || (self.wants != Wants::Folder && self.kind().is_none_or(|t| t.fits(name)))
    }
}

/// `&Open`: what a button says, without the mark for the keyboard.
pub fn plain(label: &str) -> String {
    let mut out = String::new();
    let mut it = label.chars().peekable();
    while let Some(c) = it.next() {
        if c == '&' {
            if it.peek() == Some(&'&') {
                out.push(it.next().unwrap());
            }
        } else {
            out.push(c);
        }
    }
    // Languages without these letters write `打开(&O)`.
    if let Some(i) = out.rfind('(').filter(|i| label.contains("(&") && out[*i..].chars().count() == 3) {
        out.truncate(i);
    }
    out.trim().to_string()
}
/// `Address: C:\Windows` in any language: the path in it, or the name of the place.
pub fn address(text: &str) -> &str {
    let b = text.as_bytes();
    // A path has its own colon, after one letter.
    let drive = (1..b.len()).find(|i| b[*i] == b':' && b[*i - 1].is_ascii_alphabetic() && b.get(*i + 1) == Some(&b'\\') && (*i == 1 || !b[*i - 2].is_ascii_alphanumeric()));
    if let Some(i) = drive {
        return &text[i - 1..];
    }
    if let Some(i) = text.find(r"\\") {
        return &text[i..];
    }
    text.split_once(": ").map_or(text, |t| t.1).trim()
}
/// How several files are written into the field for the name.
pub fn written(paths: &[String]) -> String {
    match paths {
        [one] => one.clone(),
        v => v.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types() {
        let t = Type::read("Pictures (*.png;*.JPG)");
        assert_eq!((t.label.as_str(), t.masks.len()), ("Pictures", 2));
        assert!(t.fits("a.PNG") && t.fits("b.jpg") && !t.fits("b.jpeg") && !t.fits("png"));
        assert!(Type::read("All files (*.*)").fits("no ending"));
        // Nothing is said about the masks: everything is shown.
        assert!(Type::read("Text files").fits("a.exe"));
        assert_eq!(Type::read("Report (final)").label, "Report (final)");
        assert_eq!(Type::read("*.txt").masks, ["*.txt"]);
        assert_eq!(Type::read("(*.txt)").label, "(*.txt)");
        assert!(Type::read("Archives (*.tar.*)").fits("a.tar.gz") && !Type::read("Archives (*.tar.*)").fits("a.gz"));
        assert!(Type::read("Notes (note?.md, x*)").fits("note1.md"));
        assert!(Type::read("Broken (*.a").masks.is_empty());
    }
    #[test]
    fn labels() {
        assert_eq!(plain("&Open"), "Open");
        assert_eq!(plain("Save && close"), "Save & close");
        assert_eq!(plain("打开(&O)"), "打开");
        assert_eq!(plain("Send (now)"), "Send (now)");
    }
    #[test]
    fn addresses() {
        assert_eq!(address(r"Address: C:\Windows"), r"C:\Windows");
        assert_eq!(address(r"Adres: D:\a: b"), r"D:\a: b");
        assert_eq!(address(r"Address: \\nas\films"), r"\\nas\films");
        assert_eq!(address("Address: Documents"), "Documents");
        assert_eq!(address("Quick access"), "Quick access");
    }
    #[test]
    fn several() {
        assert_eq!(written(&[r"C:\a b".into()]), r"C:\a b");
        assert_eq!(written(&["a".into(), "b c".into()]), r#""a" "b c""#);
    }
    #[test]
    fn folders_only() {
        let a = Ask { wants: Wants::Folder, ..Default::default() };
        assert!(a.shows("x", true) && !a.shows("x.txt", false));
    }
}
