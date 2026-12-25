//! Markdown for reading, not for printing: headings, lists, tables, quotes, code and the marks inside a line.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub gone: bool,
    pub link: bool,
}
/// Text without its marks, and which bytes of it have which.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub text: String,
    pub marks: Vec<(std::ops::Range<usize>, Mark)>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Line),
    Para(Line),
    /// How deep, what stands before it (`•`, `3.`), and whether it is ticked, if it can be.
    Item(usize, String, Option<bool>, Line),
    Quote(Line),
    /// The language and the lines.
    Code(String, Vec<String>),
    Table(Vec<Vec<Line>>),
    Rule,
}

pub fn parse(s: &str) -> Vec<Block> {
    let lines: Vec<&str> = s.lines().collect();
    let mut out = vec![];
    let mut para: Vec<&str> = vec![];
    let mut i = 0;
    // What stands between two lines of dashes at the very top is about the file.
    if lines.first().is_some_and(|l| l.trim_end() == "---") {
        if let Some(end) = lines.iter().skip(1).take(60).position(|l| l.trim_end() == "---") {
            i = end + 2;
        }
    }
    fn close(para: &mut Vec<&str>, out: &mut Vec<Block>) {
        if !para.is_empty() {
            out.push(Block::Para(line(&para.join(" "))));
            para.clear();
        }
    }
    while i < lines.len() {
        let l = lines[i];
        let t = l.trim();
        let indent = l.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum::<usize>();
        i += 1;
        if t.is_empty() {
            close(&mut para, &mut out);
            continue;
        }
        if let Some(fence) = ["```", "~~~"].into_iter().find(|f| t.starts_with(f)) {
            close(&mut para, &mut out);
            let mut body = vec![];
            while i < lines.len() && !lines[i].trim_start().starts_with(fence) {
                // Code in an item is set in as far as its fence.
                let own = lines[i].len() - lines[i].trim_start_matches(' ').len();
                body.push(lines[i][own.min(indent)..].replace('\t', "    "));
                i += 1;
            }
            i += 1;
            out.push(Block::Code(t[3..].split_whitespace().next().unwrap_or("").to_lowercase(), body));
            continue;
        }
        let hashes = t.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with([' ', '\t']) {
            close(&mut para, &mut out);
            out.push(Block::Heading(hashes as u8, line(t[hashes..].trim().trim_end_matches('#').trim_end())));
            continue;
        }
        // A line under a line makes a heading of it.
        if !para.is_empty() && t.len() >= 2 && (t.bytes().all(|b| b == b'=') || t.bytes().all(|b| b == b'-')) {
            let h = line(&para.join(" "));
            para.clear();
            out.push(Block::Heading(if t.starts_with('=') { 1 } else { 2 }, h));
            continue;
        }
        let bare: String = t.chars().filter(|c| !c.is_whitespace()).collect();
        if bare.len() >= 3 && ['-', '*', '_'].iter().any(|c| bare.chars().all(|x| x == *c)) {
            close(&mut para, &mut out);
            out.push(Block::Rule);
            continue;
        }
        if t.starts_with('|') && lines.get(i).is_some_and(|n| ruler(n)) {
            close(&mut para, &mut out);
            let mut rows = vec![cells(t)];
            i += 1;
            while let Some(n) = lines.get(i).filter(|n| n.trim_start().starts_with('|')) {
                rows.push(cells(n.trim()));
                i += 1;
            }
            let n = rows[0].len();
            rows.iter_mut().for_each(|r| r.resize(n, Line::default()));
            out.push(Block::Table(rows));
            continue;
        }
        if let Some(q) = t.strip_prefix('>') {
            close(&mut para, &mut out);
            let q = q.trim();
            match out.last_mut() {
                // The next line of the same quote.
                Some(Block::Quote(old)) if !q.is_empty() && i > 1 && lines[i - 2].trim_start().starts_with('>') && lines[i - 2].trim().len() > 1 => {
                    let more = line(q);
                    let at = old.text.len() + 1;
                    old.text = format!("{} {}", old.text, more.text);
                    old.marks.extend(more.marks.into_iter().map(|(r, m)| (r.start + at..r.end + at, m)));
                }
                _ if q.is_empty() => {}
                _ => out.push(Block::Quote(line(q))),
            }
            continue;
        }
        if let Some((mark, rest)) = bullet(t) {
            close(&mut para, &mut out);
            let (done, rest) = match rest.get(..4).map(str::to_lowercase).as_deref() {
                Some("[ ] ") => (Some(false), &rest[4..]),
                Some("[x] ") => (Some(true), &rest[4..]),
                _ => (None, rest),
            };
            out.push(Block::Item((indent / 2).min(6), mark, done, line(rest.trim())));
            continue;
        }
        // The rest of an item, set in under it.
        if para.is_empty() && indent >= 2 {
            if let Some(Block::Item(.., old)) = out.last_mut().filter(|_| i > 1 && !lines[i - 2].trim().is_empty()) {
                let more = line(t);
                let at = old.text.len() + 1;
                old.text = format!("{} {}", old.text, more.text);
                old.marks.extend(more.marks.into_iter().map(|(r, m)| (r.start + at..r.end + at, m)));
                continue;
            }
        }
        // Tags of HTML around pictures and the like say nothing here.
        if t.starts_with('<') && t.ends_with('>') && !t.starts_with("<http") {
            let bare = untagged(t);
            if bare.trim().is_empty() {
                continue;
            }
        }
        para.push(t);
    }
    close(&mut para, &mut out);
    out
}
fn untagged(s: &str) -> String {
    let mut inside = false;
    s.chars()
        .filter(|c| {
            match c {
                '<' => inside = true,
                '>' => {
                    inside = false;
                    return false;
                }
                _ => {}
            }
            !inside
        })
        .collect()
}
fn ruler(l: &str) -> bool {
    let t = l.trim();
    t.contains('-') && t.contains('|') && t.chars().all(|c| "|-: ".contains(c))
}
fn cells(t: &str) -> Vec<Line> {
    let t = t.trim().trim_start_matches('|');
    let t = t.strip_suffix('|').unwrap_or(t);
    t.replace("\\|", "\u{1}").split('|').map(|c| line(&c.trim().replace('\u{1}', "|"))).collect()
}
fn bullet(t: &str) -> Option<(String, &str)> {
    if let Some(r) = ["- ", "* ", "+ "].iter().find_map(|b| t.strip_prefix(b)) {
        return Some(("•".into(), r));
    }
    let n = t.bytes().take_while(|b| b.is_ascii_digit()).count();
    let r = &t[n..];
    ((1..=9).contains(&n) && (r.starts_with(". ") || r.starts_with(") "))).then(|| (format!("{}.", &t[..n]), &r[2..]))
}

/// Take the marks out of a line and remember where they were.
pub fn line(s: &str) -> Line {
    let mut l = Line::default();
    inside(s, Mark::default(), &mut l);
    l
}
fn put(l: &mut Line, s: &str, m: Mark) {
    if s.is_empty() {
        return;
    }
    let from = l.text.len();
    l.text.push_str(s);
    if m != Mark::default() {
        match l.marks.last_mut() {
            Some((r, was)) if r.end == from && *was == m => r.end = l.text.len(),
            _ => l.marks.push((from..l.text.len(), m)),
        }
    }
}
fn inside(s: &str, m: Mark, l: &mut Line) {
    let b = s.as_bytes();
    let mut i = 0;
    let mut from = 0;
    while i < b.len() {
        let rest = &s[i..];
        let word = |at: usize| at < b.len() && (b[at].is_ascii_alphanumeric() || b[at] >= 0x80);
        // How long the mark is, what it holds, and what comes after it.
        let found: Option<(&str, Mark, usize)> = match b[i] {
            b'\\' if b.get(i + 1).is_some_and(|c| c.is_ascii_punctuation()) => Some((&s[i + 1..i + 2], m, 2)),
            b'`' => {
                let n = rest.bytes().take_while(|c| *c == b'`').count();
                rest[n..].find(&"`".repeat(n)).map(|e| (rest[n..n + e].trim_matches(' '), Mark { code: true, ..m }, n * 2 + e))
            }
            b'*' | b'_' | b'~' => {
                let c = b[i];
                let n = rest.bytes().take_while(|x| *x == c).count().min(3);
                let open = rest[n..].starts_with(|x: char| !x.is_whitespace()) && (c != b'_' || i == 0 || !word(i - 1)) && (c != b'~' || n == 2);
                open.then(|| {
                    let tag = &rest[..n];
                    rest[n..].match_indices(tag).map(|e| e.0).find(|e| *e > 0 && !rest[n..n + e].ends_with(' ') && (c != b'_' || !word(i + n + e + n)) && b.get(i + n + e + n) != Some(&c)).map(|e| {
                        let k = if c == b'~' { Mark { gone: true, ..m } } else { Mark { bold: m.bold || n >= 2, italic: m.italic || n != 2, ..m } };
                        (&rest[n..n + e], k, n * 2 + e)
                    })
                })
                .flatten()
            }
            b'!' if rest.starts_with("![") => link(&rest[1..]).map(|(t, n)| (t, Mark { italic: true, ..m }, n + 1)),
            b'[' => link(rest).map(|(t, n)| (t, Mark { link: true, ..m }, n)),
            b'<' => rest.find('>').and_then(|e| {
                let t = &rest[1..e];
                let address = t.starts_with("http") || t.starts_with("mailto:");
                let tag = t.trim_start_matches('/').starts_with(|c: char| c.is_ascii_alphabetic() || c == '!');
                if address {
                    Some((t, Mark { link: true, ..m }, e + 1))
                } else {
                    tag.then_some(("", m, e + 1))
                }
            }),
            _ => None,
        };
        match found {
            Some((t, k, n)) => {
                put(l, &s[from..i], m);
                if k.code || b[i] == b'\\' {
                    put(l, t, k);
                } else {
                    inside(t, k, l);
                }
                i += n;
                from = i;
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    put(l, &s[from..], m);
}
/// `[text](address)` or `[text][name]`: the text, and how long all of it is.
fn link(s: &str) -> Option<(&str, usize)> {
    let mut deep = 0;
    let end = s.char_indices().find_map(|(i, c)| {
        deep += (c == '[') as i32 - (c == ']') as i32;
        (deep == 0).then_some(i)
    })?;
    let after = &s[end + 1..];
    let close = match after.chars().next()? {
        '(' => {
            let mut deep = 0;
            after.char_indices().find_map(|(i, c)| {
                deep += (c == '(') as i32 - (c == ')') as i32;
                (deep == 0).then_some(i)
            })?
        }
        '[' => after.find(']')?,
        _ => return None,
    };
    Some((&s[1..end], end + 1 + close + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn marked(s: &str) -> Vec<(String, Mark)> {
        let l = line(s);
        l.marks.iter().map(|(r, m)| (l.text[r.clone()].to_string(), *m)).collect()
    }
    #[test]
    fn marks_inside_a_line() {
        let m = Mark::default();
        assert_eq!(line("a **b** *c* `d*e*`").text, "a b c d*e*");
        assert_eq!(
            marked("**b** *c* `d*e*` ~~f~~"),
            [("b".into(), Mark { bold: true, ..m }), ("c".into(), Mark { italic: true, ..m }), ("d*e*".into(), Mark { code: true, ..m }), ("f".into(), Mark { gone: true, ..m })]
        );
        assert_eq!(marked("***x***"), [("x".into(), Mark { bold: true, italic: true, ..m })]);
        assert_eq!(marked("**a [b](http://c.d/(e)) f**")[1], ("b".into(), Mark { bold: true, link: true, ..m }));
        for plain in ["snake_case_name", "2 * 3 * 4", "a ~ b", "[not a link]", "zażółć **", "5 < 6 and 7 > 2"] {
            assert_eq!(line(plain), Line { text: plain.into(), marks: vec![] }, "{plain}");
        }
        assert_eq!(line(r"\*so\* <br/>x ![pic](a.png)").text, "*so* x pic");
    }
    #[test]
    fn blocks() {
        let b = parse("---\ntitle: x\n---\n# One #\ntext\ngoes on\n\nTwo\n---\n- a\n  more\n  - [x] b\n3. c\n> q\n> r\n\n```Rust ignore\nfn a() {\n    b\n}\n```\n***\n| a | b |\n|---|:-:|\n| `x\\|y` |\n<p align=\"center\">\n");
        let text = |l: &Line| l.text.clone();
        assert!(matches!(&b[0], Block::Heading(1, l) if l.text == "One"));
        assert!(matches!(&b[1], Block::Para(l) if l.text == "text goes on"));
        assert!(matches!(&b[2], Block::Heading(2, l) if l.text == "Two"));
        assert!(matches!(&b[3], Block::Item(0, m, None, l) if l.text == "a more" && m == "•"));
        assert!(matches!(&b[4], Block::Item(1, _, Some(true), l) if l.text == "b"));
        assert!(matches!(&b[5], Block::Item(0, m, None, _) if m == "3."));
        assert!(matches!(&b[6], Block::Quote(l) if l.text == "q r"));
        assert_eq!(b[7], Block::Code("rust".into(), vec!["fn a() {".into(), "    b".into(), "}".into()]));
        assert_eq!(b[8], Block::Rule);
        assert!(matches!(&b[9], Block::Table(r) if r.len() == 2 && text(&r[1][0]) == "x|y" && r[1].len() == 2));
        assert_eq!(b.len(), 10);
    }
    #[test]
    fn anything_can_be_read() {
        // Bits of Markdown put together in every order; nothing may fall over.
        let bits = ["**", "`", "[", "](", ")", "_", "ż", "\n", "|", "|-|", "> ", "- ", "```", "#", " ", "<", ">", "\\", "~~", "1. "];
        let mut seed = 7u64;
        for _ in 0..4000 {
            let mut s = String::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s.push_str(bits[(seed >> 33) as usize % bits.len()]);
            }
            for b in parse(&s) {
                if let Block::Para(l) | Block::Heading(_, l) | Block::Quote(l) | Block::Item(.., l) = b {
                    assert!(l.marks.iter().all(|(r, _)| l.text.get(r.clone()).is_some()), "{s:?}");
                }
            }
        }
    }
}
