//! Emoji and signs with their names, from the Unicode data (see docs/THIRD-PARTY.txt), and how to find them.
use crate::search::fold;
use std::sync::OnceLock;

pub struct Emoji {
    pub sign: &'static str,
    pub group: Group,
    /// English, then Polish: the name, and words that go with it.
    name: [&'static str; 2],
    more: [&'static str; 2],
}
impl Emoji {
    pub fn name(&self) -> &'static str {
        self.name[crate::i18n::polish() as usize]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Group {
    /// Those used last, or what was looked for.
    #[default]
    Recent,
    Faces,
    People,
    Nature,
    Food,
    Fun,
    Travel,
    Things,
    Symbols,
    Signs,
}
impl Group {
    pub const ALL: [Group; 10] = [Group::Recent, Group::Faces, Group::People, Group::Nature, Group::Food, Group::Fun, Group::Travel, Group::Things, Group::Symbols, Group::Signs];
}

pub fn all() -> &'static [Emoji] {
    static T: OnceLock<Vec<Emoji>> = OnceLock::new();
    T.get_or_init(|| {
        let line = |l: &'static str| {
            let mut p = l.split('\t');
            let group = Group::ALL[p.next()?.parse::<usize>().ok()? + 1];
            let sign = p.next()?;
            let mut next = || p.next().unwrap_or("");
            let (a, b, c, d) = (next(), next(), next(), next());
            Some(Emoji { sign, group, name: [a, c], more: [b, d] })
        };
        include_str!("emoji.txt").lines().filter_map(line).collect()
    })
}

/// Every word has to begin one of theirs, in either language. The best first.
pub fn find(query: &str) -> Vec<u16> {
    let low = |s: &str| s.chars().map(fold).collect::<String>();
    let words: Vec<String> = query.split_whitespace().map(low).collect();
    let mut v: Vec<(i32, u16)> = vec![];
    for (i, e) in all().iter().enumerate() {
        let score = |k: usize| -> Option<i32> {
            let (name, more) = (low(e.name[k]), low(e.more[k]));
            let mut sum = 0;
            for w in &words {
                let begins = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|x| x.starts_with(w.as_str())).map(|x| (x.len() == w.len()) as i32).max();
                sum += match (begins(&name), begins(&more)) {
                    (Some(whole), _) => 60 + 30 * whole + if name.starts_with(w.as_str()) { 20 } else { 0 },
                    (None, Some(whole)) => 30 + 30 * whole,
                    _ => return None,
                };
            }
            Some(sum - name.chars().count() as i32 / 6)
        };
        let s = if query.trim() == e.sign { Some(1000) } else { score(0).max(score(1)) };
        if let Some(s) = s {
            v.push((-s, i as u16));
        }
    }
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}
/// Those of a group; for `Recent` the ones given, and then some that everybody uses.
pub fn of(g: Group, recent: &[String]) -> Vec<u16> {
    let at = |s: &str| all().iter().position(|e| e.sign == s).map(|i| i as u16);
    if g != Group::Recent {
        return all().iter().enumerate().filter(|(_, e)| e.group == g).map(|(i, _)| i as u16).collect();
    }
    const USUAL: &str = "😂 ❤️ 🤣 👍 😭 🙏 😘 🥰 😍 😊 🎉 😁 💕 🥺 😅 🔥 🤦 🤷 😢 🤔 😎 👌 💪 👏 🙌 😴 🤝 ✅ 👀 💯 🚀 ✨ 😡 🥳 👋 💔 🤯 😬 🙄 ☕";
    let mut v = vec![];
    for i in recent.iter().map(|s| s.as_str()).chain(USUAL.split(' ')).filter_map(at) {
        if !v.contains(&i) {
            v.push(i);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn first(q: &str) -> &'static str {
        find(q).first().map_or("", |i| all()[*i as usize].sign)
    }
    #[test]
    fn they_are_found() {
        assert!(all().len() > 1500);
        assert_eq!(first("rocket"), "🚀");
        assert_eq!(first("rakieta"), "🚀");
        assert_eq!(first("thumbs up"), "👍");
        assert_eq!(first("em dash"), "—");
        assert_eq!(first("euro"), "€");
        assert_eq!(first("🚀"), "🚀");
        assert!(find("lol").iter().any(|i| all()[*i as usize].sign == "😂"));
        assert!(find("xyzzy").is_empty());
    }
    #[test]
    fn groups() {
        for g in Group::ALL {
            assert!(of(g, &[]).len() >= 39, "{g:?} {}", of(g, &[]).len());
        }
        let v = of(Group::Recent, &["€".into(), "👍".into()]);
        assert_eq!((all()[v[0] as usize].sign, all()[v[1] as usize].sign), ("€", "👍"));
    }
}
