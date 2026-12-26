//! Files and texts between the computer and a phone, through a page that only the two of them know the address of.
//! Here is what does not need the net: reading what a browser asks for, names that are safe, and the page itself.

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub how: String,
    /// What comes after the secret, without a slash in front: `file/3`, or nothing for the page itself.
    pub what: String,
    /// `name=…` and `v=…`, already in plain letters.
    pub with: Vec<(String, String)>,
    pub length: Option<u64>,
    pub waits: bool,
}
impl Ask {
    pub fn get(&self, k: &str) -> &str {
        self.with.iter().find(|w| w.0 == k).map_or("", |w| &w.1)
    }
}
/// The head of a request, if it knows the secret.
pub fn read(head: &str, key: &str) -> Option<Ask> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (how, target) = (first.next()?, first.next()?);
    first.next().filter(|v| v.starts_with("HTTP/1."))?;
    let (path, with) = target.split_once('?').unwrap_or((target, ""));
    let mut path = path.strip_prefix('/')?.splitn(2, '/');
    if key.len() < 16 || !same(path.next()?, key) {
        return None;
    }
    let mut out = Ask {
        how: how.into(),
        what: plain(path.next().unwrap_or("")),
        with: with.split('&').filter_map(|w| w.split_once('=')).map(|(k, v)| (plain(k), plain(v))).collect(),
        length: None,
        waits: false,
    };
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim();
        match k.to_ascii_lowercase().as_str() {
            // One that cannot be understood is not taken for none.
            "content-length" if out.length.is_none() => out.length = Some(v.parse().ok()?),
            "content-length" | "transfer-encoding" => return None,
            "expect" => out.waits = v.eq_ignore_ascii_case("100-continue"),
            _ => {}
        }
    }
    Some(out)
}
/// Takes as long for a wrong one as for the right one.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |n, (x, y)| n | x ^ y) == 0
}
fn plain(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(x), Some(y)) => {
                out.push((x * 16 + y) as u8);
                i += 3;
            }
            (b'+', ..) => {
                out.push(b' ');
                i += 1;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// A name Windows takes, that leads nowhere else.
pub fn name(s: &str) -> String {
    let last = s.rsplit(['/', '\\']).next().unwrap_or("");
    let mut n: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    n = n.trim().trim_end_matches(['.', ' ']).trim_start_matches('.').to_string();
    if n.chars().count() > 120 {
        let ext = n.rsplit_once('.').map(|x| x.1.to_string()).filter(|e| e.chars().count() < 10);
        n = n.chars().take(110).collect();
        if let Some(e) = ext {
            n = format!("{}.{e}", n.trim_end_matches('.'));
        }
    }
    let stem = n.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit());
    match n.is_empty() {
        true => "File".into(),
        false if device => format!("_{n}"),
        false => n,
    }
}
/// The same with a number, for when there is one already.
pub fn again(name: &str, n: u32) -> String {
    match name.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() => format!("{a} ({n}).{b}"),
        _ => format!("{name} ({n})"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub id: u32,
    pub path: String,
    pub size: u64,
}
impl Offer {
    pub fn name(&self) -> &str {
        self.path.rsplit(['\\', '/']).next().unwrap_or(&self.path)
    }
}
/// What there is to fetch, for the page.
pub fn list(version: u64, all: &[Offer], text: bool) -> String {
    let files: Vec<_> = all.iter().map(|o| serde_json::json!({"id": o.id, "name": o.name(), "size": o.size})).collect();
    serde_json::json!({"v": version, "files": files, "text": text}).to_string()
}
/// How a file is announced: the name in both ways, for old readers and for new ones.
pub fn heading(o: &Offer) -> String {
    let simple: String = o.name().chars().map(|c| if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' { c } else { '_' }).collect();
    let kind = match crate::listing::extension(o.name()).as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    };
    format!("Content-Type: {kind}\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"{simple}\"; filename*=UTF-8''{}", o.size, crate::search::encode(o.name()))
}

/// The page, for this computer.
pub fn page(computer: &str) -> String {
    use crate::i18n::tr;
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut p = include_str!("share.html").replace("{computer}", &safe(computer)).replace("{lang}", if crate::i18n::polish() { "pl" } else { "en" });
    let texts = [
        ("{send}", tr("Send to the computer")),
        ("{pick}", tr("Photos, videos and files")),
        ("{here}", tr("For you")),
        ("{none}", tr("What you send from the computer shows up here")),
        ("{write}", tr("Text or a link")),
        ("{copy}", tr("Put it on the clipboard")),
        ("{take}", tr("Copy the text from the computer")),
        ("{sent}", tr("Sent")),
        ("{lost}", tr("The computer does not answer")),
        ("{home}", tr("Tip: Share, then Add to Home Screen, and it is always at hand.")),
    ];
    for (k, t) in texts {
        p = p.replace(k, &safe(t));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "0123456789abcdefXYZ";
    #[test]
    fn only_with_the_secret() {
        let ask = |t: &str| read(&format!("GET {t} HTTP/1.1\r\nHost: x\r\n"), KEY);
        assert_eq!(ask("/0123456789abcdefXYZ/").unwrap().what, "");
        assert_eq!(ask("/0123456789abcdefXYZ").unwrap().what, "");
        let a = ask("/0123456789abcdefXYZ/up?name=a%20b%C5%BC.jpg&v=3").unwrap();
        assert_eq!((a.what.as_str(), a.get("name"), a.get("v"), a.get("w")), ("up", "a bż.jpg", "3", ""));
        for bad in ["/", "/0123456789abcdefXYz/", "/0123456789abcdef", "//", "x", "/%30123456789abcdefXYZ/"] {
            assert!(ask(bad).is_none(), "{bad}");
        }
        assert!(read("GET // HTTP/1.1\r\n", "").is_none() && read("", KEY).is_none() && read("GET", KEY).is_none());
    }
    #[test]
    fn how_much_comes() {
        let h = |x: &str| read(&format!("PUT /{KEY}/up HTTP/1.1\r\n{x}\r\n"), KEY);
        assert_eq!(h("content-length: 12").unwrap().length, Some(12));
        assert!(h("Expect: 100-continue").unwrap().waits);
        for bad in ["Content-Length: -1", "Content-Length: 1\r\nContent-Length: 2", "Transfer-Encoding: chunked", "Content-Length: 99999999999999999999999"] {
            assert!(h(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn names_stay_where_they_are() {
        for (a, b) in [
            ("..\\..\\x.exe", "x.exe"),
            ("../../etc/passwd", "passwd"),
            ("a:b?.txt", "a_b_.txt"),
            ("..", "File"),
            ("", "File"),
            ("nul.txt", "_nul.txt"),
            ("COM1", "_COM1"),
            (".hidden", "hidden"),
            ("x. . ", "x"),
            ("IMG 1.HEIC", "IMG 1.HEIC"),
        ] {
            assert_eq!(name(a), b, "{a}");
        }
        let long = name(&format!("{}.jpeg", "ż".repeat(300)));
        assert!(long.chars().count() < 120 && long.ends_with(".jpeg"));
        assert_eq!((again("a.tar.gz", 2).as_str(), again("a", 3).as_str()), ("a.tar (2).gz", "a (3)"));
    }
    #[test]
    fn a_name_cannot_break_the_answer() {
        let o = Offer { id: 1, path: "C:\\x\\a\"b\r\nż.png".into(), size: 5 };
        let h = heading(&o);
        assert!(h.contains("filename=\"a_b___.png\"") && h.contains("filename*=UTF-8''a%22b%0D%0A%C5%BC.png") && h.contains("image/png") && h.lines().count() == 3);
        assert!(list(3, &[o], true).contains("\"v\":3"));
        let p = page("<PC>");
        assert!(p.contains("&lt;PC&gt;") && !p.contains("{send}") && !p.contains("{computer}"));
    }
}
