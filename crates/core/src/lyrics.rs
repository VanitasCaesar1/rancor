//! The words of a song with the time of each line, as LRCLIB has them, and finding out from the
//! title of a video which song it is.
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    /// Seconds from the beginning and what is sung then; empty while nobody sings.
    lines: Vec<(f64, String)>,
}

/// Longer lines are shown in parts.
const LONG: usize = 38;

impl Lyrics {
    /// `[01:02.34] words`; a line sung more than once has several times in front.
    pub fn parse(lrc: &str) -> Lyrics {
        let mut lines = vec![];
        let mut shift = 0.0;
        for l in lrc.lines() {
            let (mut rest, mut times) = (l.trim(), vec![]);
            while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
                if let Some(ms) = tag.strip_prefix("offset:") {
                    shift = ms.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
                } else if let Some(t) = time(tag) {
                    times.push(t);
                } else {
                    break;
                }
                rest = after.trim_start();
            }
            lines.extend(times.into_iter().map(|t| (t, rest.trim().to_string())));
        }
        lines.iter_mut().for_each(|l| l.0 = (l.0 - shift).max(0.0));
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        Lyrics { lines: apart(lines) }
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
    /// What is sung at `t`.
    pub fn at(&self, t: f64) -> Option<&str> {
        let i = self.lines.partition_point(|l| l.0 <= t);
        self.lines[..i].last().map(|l| l.1.as_str()).filter(|s| !s.is_empty())
    }
    /// When something else is.
    pub fn next(&self, t: f64) -> Option<f64> {
        self.lines.get(self.lines.partition_point(|l| l.0 <= t)).map(|l| l.0)
    }
}
fn time(tag: &str) -> Option<f64> {
    let (m, s) = tag.split_once(':')?;
    Some(m.parse::<u32>().ok()? as f64 * 60.0 + s.replace(':', ".").parse::<f64>().ok().filter(|s| (0.0..60.0).contains(s))?)
}
/// Break what is too long at a space near the middle, and give each part its share of the time.
fn apart(lines: Vec<(f64, String)>) -> Vec<(f64, String)> {
    let mut out = vec![];
    for (i, (t, s)) in lines.iter().enumerate() {
        let n = s.chars().count().div_ceil(LONG).max(1);
        // The last words are not dragged out over a long silence.
        let time = lines.get(i + 1).map_or(5.0, |l| l.0 - t).min(n as f64 * 4.0);
        let size = s.chars().count().div_ceil(n);
        let mut part = String::new();
        let mut k = 0;
        for w in s.split_whitespace() {
            if k + 1 < n && !part.is_empty() && part.chars().count() + 1 + w.chars().count() / 2 > size {
                out.push((t + time * k as f64 / n as f64, std::mem::take(&mut part)));
                k += 1;
            }
            if !part.is_empty() {
                part.push(' ');
            }
            part.push_str(w);
        }
        out.push((t + time * k as f64 / n as f64, part));
    }
    out
}

/// Words that say what a title is a version of, not what the song is called.
const NOISE: [&str; 21] =
    ["official", "video", "audio", "lyric", "remaster", "visuali", "music", "hd", "hq", "4k", "live", "version", "edit", "feat", "ft.", "mono", "stereo", "explicit", "from ", "clip", "session"];
fn noise(s: &str) -> bool {
    let s = s.trim().to_lowercase();
    NOISE.iter().any(|n| s.starts_with(n) || s.contains(&format!(" {n}")))
}
/// The song and who sings it, from what a player or a video page calls them.
pub fn clean(title: &str, artist: &str) -> (String, String) {
    // What is in brackets goes if it is only about the recording.
    let mut t = String::new();
    let mut rest = title;
    while let Some(i) = rest.find(['(', '[', '【']) {
        let close = rest[i..].find([')', ']', '】']).map(|j| i + j);
        t.push_str(&rest[..i]);
        let Some(j) = close else {
            rest = "";
            break;
        };
        let end = j + rest[j..].chars().next().map_or(1, char::len_utf8);
        if !noise(rest[i..j].trim_start_matches(['(', '[', '【'])) {
            t.push_str(&rest[i..end]);
        }
        rest = &rest[end..];
    }
    t.push_str(rest);
    let mut parts: Vec<&str> = t.split(['|', '•']).map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() > 1 {
        parts.retain(|p| !noise(p));
    }
    let t = parts.first().map_or(title.trim(), |p| *p).to_string();
    let who = artist.trim().trim_end_matches(" - Topic").trim_end_matches("VEVO").trim();
    let same = |a: &str, b: &str| {
        let k = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        !k(b).is_empty() && k(a).contains(&k(b))
    };
    let dash = [" - ", " – ", " — "].iter().find_map(|d| t.split_once(d));
    let (song, singer) = match dash {
        Some((a, b)) if same(a, who) => (b.to_string(), a.to_string()),
        Some((song, about)) if noise(about) => (song.to_string(), who.to_string()),
        Some((a, b)) if same(b, who) && !same(a, who) => (a.to_string(), b.to_string()),
        Some((a, b)) => (b.to_string(), a.to_string()),
        None => (t, who.to_string()),
    };
    // Who else sings is written in too many ways to search for.
    let first = |s: &str, by: &[&str]| {
        let low = s.to_lowercase();
        let cut = by.iter().filter_map(|b| low.find(b)).min().filter(|i| *i > 0 && s.is_char_boundary(*i)).unwrap_or(s.len());
        s[..cut].trim().trim_matches('"').to_string()
    };
    (first(&song, &[" ft.", " feat.", " feat ", " ft "]), first(&singer, &[",", " & ", " x ", " ft.", " feat", " ft ", " vs"]))
}
/// Where to ask for them.
pub fn address(song: &str, singer: &str) -> String {
    let e = crate::search::encode;
    format!("https://lrclib.net/api/search?track_name={}&artist_name={}", e(song), e(singer))
}
/// Of all recordings the one as long as what is playing; with another one the words would come at the wrong time.
pub fn pick(json: &str, seconds: f64) -> Option<Lyrics> {
    let v: Value = serde_json::from_str(json).ok()?;
    let (_, words) = v
        .as_array()?
        .iter()
        .filter_map(|r| Some(((r["duration"].as_f64()? - seconds).abs(), r["syncedLyrics"].as_str().filter(|s| !s.is_empty())?)))
        .filter(|r| r.0 <= 3.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(Lyrics::parse(words)).filter(|l| !l.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_come_at_their_time() {
        let l = Lyrics::parse("[ar:Someone]\n[00:10.50]One\n[00:12.00] \n[00:20.00][00:30.00] Again\n");
        assert_eq!(l.at(3.0), None);
        assert_eq!(l.next(3.0), Some(10.5));
        assert_eq!(l.at(11.0), Some("One"));
        assert_eq!(l.at(13.0), None);
        assert_eq!(l.at(21.0), Some("Again"));
        assert_eq!(l.at(99.0), Some("Again"));
        assert_eq!(l.next(30.0), None);
        assert!(Lyrics::parse("Just words\nwithout times").is_empty());
        assert_eq!(Lyrics::parse("[offset:500]\n[00:10.00]x").next(0.0), Some(9.5));
    }
    #[test]
    fn long_lines_are_shown_in_parts() {
        let s = "This is a rather long line that somebody sings very quickly without a break";
        let l = Lyrics::parse(&format!("[00:10.00]{s}\n[00:14.00]Next"));
        let (a, b) = (l.at(10.0).unwrap(), l.at(12.5).unwrap());
        assert_eq!(format!("{a} {b}"), s);
        assert!(a.chars().count() < 45 && b.chars().count() < 45, "{a} / {b}");
        assert_eq!(l.at(14.0), Some("Next"));
    }
    #[test]
    fn titles_of_videos_are_understood() {
        let c = |t: &str, a: &str| clean(t, a);
        let is = |s: &str, a: &str| (s.to_string(), a.to_string());
        assert_eq!(c("The Band, Little Singer - I'm a Seagull | OFFICIAL VIDEO", "The Band"), is("I'm a Seagull", "The Band"));
        assert_eq!(c("The Band - Harbour (Official Music Video) [4K]", "TheBandVEVO"), is("Harbour", "The Band"));
        assert_eq!(c("Harbour - Remastered 2011", "The Band"), is("Harbour", "The Band"));
        assert_eq!(c("Harbour (feat. Somebody)", "The Band, Somebody"), is("Harbour", "The Band"));
        assert_eq!(c("Harbour", "The Band - Topic"), is("Harbour", "The Band"));
        assert_eq!(c("Harbour – The Band", "The Band"), is("Harbour", "The Band"));
        assert_eq!(c("Harbour (Part Two)", "The Band"), is("Harbour (Part Two)", "The Band"));
        assert_eq!(c("Żółw ft. Ktoś", "Zespół"), is("Żółw", "Zespół"));
        assert_eq!(c("The Band - Live Forever", "The Band"), is("Live Forever", "The Band"));
        assert_eq!(c("(unclosed", ""), is("(unclosed", ""));
    }
    #[test]
    fn only_a_recording_of_the_same_length_will_do() {
        let j = r#"[{"duration":200.0,"syncedLyrics":"[00:01.00]a"},{"duration":181.0,"syncedLyrics":"[00:01.00]b"},{"duration":180.0,"syncedLyrics":null}]"#;
        assert_eq!(pick(j, 180.0).unwrap().at(2.0), Some("b"));
        assert_eq!(pick(j, 190.0), None);
        assert_eq!(pick("nonsense", 1.0), None);
    }
}
