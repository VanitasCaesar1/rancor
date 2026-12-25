//! Colours for source code. One small reader that knows words, strings, numbers and comments does well
//! enough for all common languages, and never takes long.
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Word,
    String,
    Number,
    Comment,
    /// A name that is called, or a type.
    Name,
}

/// How a language writes comments, and what goes on over the end of a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tongue {
    line: &'static str,
    block: Option<(&'static str, &'static str)>,
    /// Text in backquotes, over many lines.
    ticks: bool,
    /// In JSON and the like a word before a colon is a name.
    data: bool,
    tags: bool,
}
impl Tongue {
    pub fn of(ext: &str) -> Tongue {
        let c = Tongue { line: "//", block: Some(("/*", "*/")), ..Default::default() };
        let hash = Tongue { line: "#", ..Default::default() };
        let tags = Tongue { block: Some(("<!--", "-->")), tags: true, ..Default::default() };
        match ext {
            "js" | "ts" | "tsx" | "jsx" | "mjs" | "cjs" | "go" | "javascript" | "typescript" => Tongue { ticks: true, ..c },
            "json" | "jsonc" => Tongue { data: true, ..c },
            "css" | "scss" => Tongue { data: true, ..c },
            "py" | "python" | "sh" | "bash" | "shell" | "rb" | "r" | "pl" | "ps1" | "psm1" | "powershell" | "ex" | "exs" | "gitignore" | "env" => hash,
            "toml" | "yaml" | "yml" | "lock" | "conf" => Tongue { data: true, ..hash },
            "ini" | "reg" => Tongue { line: ";", data: true, ..Default::default() },
            "sql" | "lua" | "hs" => Tongue { line: "--", ..Default::default() },
            "html" | "htm" | "xml" | "vue" | "svelte" | "svg" => tags,
            _ => c,
        }
    }
}

const WORDS: &str = " abstract and as assert async await begin bool boolean break case catch char class const continue crate declare def default defer del delete do double dyn elif else elseif elsif end enum except export extends extern false False final finally float fn for foreach from func function global go goto if impl implements import in include instanceof int interface internal is lambda let local long loop match mod module move mut namespace new nil None nonlocal not null nullptr operator or override package param pass private protected pub public raise readonly ref require return self Self sealed select short signed sizeof static string struct super switch then this throw throws trait true True try type typedef typeof undefined union unless unsafe unsigned until use using var virtual void volatile when where while with yield SELECT FROM WHERE INSERT INTO UPDATE DELETE CREATE TABLE JOIN LEFT INNER ON GROUP BY ORDER LIMIT VALUES SET NULL AND OR NOT AS PRIMARY KEY ";

/// What a line ends inside of, for the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Inside {
    #[default]
    Nothing,
    Comment,
    Ticks,
}

/// The coloured parts of one line, in order, as bytes of it.
pub fn line(s: &str, t: Tongue, state: &mut Inside) -> Vec<(Range<usize>, Tint)> {
    let mut out = vec![];
    let b = s.as_bytes();
    let mut i = 0;
    let to = |from: usize, end: &str| s[from..].find(end).map(|e| from + e + end.len());
    while i < b.len() {
        let end = match *state {
            Inside::Comment => t.block.map(|x| x.1),
            Inside::Ticks => Some("`"),
            Inside::Nothing => None,
        };
        if let Some(end) = end {
            let tint = if *state == Inside::Comment { Tint::Comment } else { Tint::String };
            let e = to(i, end);
            if e.is_some() {
                *state = Inside::Nothing;
            }
            out.push((i..e.unwrap_or(b.len()), tint));
            i = e.unwrap_or(b.len());
            continue;
        }
        let rest = &s[i..];
        // In a shell `#` in the middle of a word is no comment, and neither is the one of a colour.
        if !t.line.is_empty() && rest.starts_with(t.line) && (t.line != "#" || i == 0 || b[i - 1].is_ascii_whitespace()) && !(t.line == "//" && i > 0 && b[i - 1] == b':') {
            out.push((i..b.len(), Tint::Comment));
            break;
        }
        if let Some((open, _)) = t.block.filter(|x| rest.starts_with(x.0)) {
            let e = to(i + open.len(), t.block.unwrap().1);
            if e.is_none() {
                *state = Inside::Comment;
            }
            out.push((i..e.unwrap_or(b.len()), Tint::Comment));
            i = e.unwrap_or(b.len());
            continue;
        }
        let c = b[i];
        match c {
            b'`' if t.ticks => {
                let e = to(i + 1, "`");
                if e.is_none() {
                    *state = Inside::Ticks;
                }
                out.push((i..e.unwrap_or(b.len()), Tint::String));
                i = e.unwrap_or(b.len());
            }
            b'"' | b'\'' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != c {
                    j += 1 + (b[j] == b'\\') as usize;
                }
                // An apostrophe on its own: a lifetime, or a word like don't.
                if c == b'\'' && (j >= b.len() || (i > 0 && b[i - 1].is_ascii_alphanumeric())) {
                    i += 1;
                    continue;
                }
                let mut j = (j + 1).min(b.len());
                while !s.is_char_boundary(j) {
                    j += 1;
                }
                let name = t.data && s[j..].trim_start().starts_with(':');
                out.push((i..j, if name { Tint::Name } else { Tint::String }));
                i = j;
            }
            b'0'..=b'9' => {
                let n = b[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_')).count();
                out.push((i..i + n, Tint::Number));
                i += n;
            }
            b'<' if t.tags => {
                let n = rest.bytes().skip(1).take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'-' | b':' | b'!' | b'?')).count();
                if n > 0 {
                    out.push((i + 1..i + 1 + n, Tint::Word));
                }
                i += n + 1;
            }
            _ if c.is_ascii_alphabetic() || c == b'_' || c == b'@' || c == b'$' => {
                let n = 1 + b[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_' || (t.data && **c == b'-')).count();
                let w = &s[i..i + n];
                let after = s[i + n..].trim_start();
                let tint = if t.data && after.starts_with([':', '=']) {
                    Some(Tint::Name)
                } else if t.tags {
                    after.starts_with('=').then_some(Tint::Name)
                } else if WORDS.contains(&format!(" {w} ")) {
                    Some(Tint::Word)
                } else {
                    (s[i + n..].starts_with(['(', '!']) || (w.starts_with(|c: char| c.is_ascii_uppercase()) && w.bytes().any(|c| c.is_ascii_lowercase()))).then_some(Tint::Name)
                };
                if let Some(x) = tint {
                    out.push((i..i + n, x));
                }
                i += n;
            }
            _ => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parts(s: &str, ext: &str) -> Vec<(String, Tint)> {
        let mut st = Inside::Nothing;
        line(s, Tongue::of(ext), &mut st).into_iter().map(|(r, t)| (s[r].to_string(), t)).collect()
    }
    #[test]
    fn the_usual_things() {
        assert_eq!(
            parts("let x = f(\"a\\\"b\", 0x1f); // no \"end\"", "rs"),
            [("let".into(), Tint::Word), ("f".into(), Tint::Name), ("\"a\\\"b\"".into(), Tint::String), ("0x1f".into(), Tint::Number), ("// no \"end\"".into(), Tint::Comment)]
        );
        assert_eq!(parts("impl<'a> X", "rs"), [("impl".into(), Tint::Word)]);
        assert_eq!(parts("  \"key\": \"value\",", "json"), [("\"key\"".into(), Tint::Name), ("\"value\"".into(), Tint::String)]);
        assert_eq!(parts("a = \"#fff\" # c", "toml")[1..], [("\"#fff\"".into(), Tint::String), ("# c".into(), Tint::Comment)]);
        assert_eq!(parts("open(https://x.y)", "ts"), [("open".into(), Tint::Name)]);
        assert_eq!(parts("<a href=\"x\">", "html"), [("a".into(), Tint::Word), ("href".into(), Tint::Name), ("\"x\"".into(), Tint::String)]);
    }
    #[test]
    fn over_the_end_of_a_line() {
        let t = Tongue::of("js");
        let mut st = Inside::Nothing;
        assert_eq!(line("a /* b", t, &mut st), [(2..6, Tint::Comment)]);
        assert_eq!(line("c */ if `x", t, &mut st), [(0..4, Tint::Comment), (5..7, Tint::Word), (8..10, Tint::String)]);
        assert_eq!(line("y` + 1", t, &mut st), [(0..2, Tint::String), (5..6, Tint::Number)]);
        assert_eq!(st, Inside::Nothing);
    }
    #[test]
    fn anything_can_be_coloured() {
        let bits = ["\"", "'", "\\", "ż", "/*", "*/", "`", "//", "#", "<", "a", "1", " ", ":", "€"];
        let mut seed = 3u64;
        for n in 0..4000 {
            let mut s = String::new();
            for _ in 0..10 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s.push_str(bits[(seed >> 33) as usize % bits.len()]);
            }
            let mut st = Inside::Nothing;
            let v = line(&s, Tongue::of(["rs", "ts", "html", "py", "json"][n % 5]), &mut st);
            assert!(v.iter().all(|(r, _)| s.get(r.clone()).is_some()), "{s:?} {v:?}");
            assert!(v.windows(2).all(|w| w[0].0.end <= w[1].0.start), "{s:?} {v:?}");
        }
    }
}
