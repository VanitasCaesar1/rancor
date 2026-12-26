//! Pictures of apps and songs, out of what Apple's public directory answers.
use serde_json::Value;

pub fn app_address(bundle: &str) -> String {
    format!("https://itunes.apple.com/lookup?bundleId={}", crate::search::encode(bundle))
}
pub fn song_address(title: &str, artist: &str) -> String {
    format!("https://itunes.apple.com/search?media=music&entity=song&limit=8&term={}", crate::search::encode(&format!("{title} {artist}")))
}
/// The picture of an app, 128 pixels wide.
pub fn app(json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    let a = v["results"].get(0)?["artworkUrl512"].as_str()?;
    sized(a, "128x128bb.png")
}
/// The cover of the song that fits best; none if it is likely to be another one.
pub fn song(json: &str, title: &str, artist: &str, seconds: f64) -> Option<String> {
    let v: Value = serde_json::from_str(json).ok()?;
    let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (t, a) = (plain(title), plain(artist));
    let score = |r: &Value| {
        let of = |k: &str| plain(r[k].as_str().unwrap_or_default());
        let (rt, ra) = (of("trackName"), of("artistName"));
        let near = |x: &str, y: &str| !x.is_empty() && !y.is_empty() && (x.contains(y) || y.contains(x));
        if !near(&rt, &t) || !a.is_empty() && !near(&ra, &a) {
            return None;
        }
        let off = r["trackTimeMillis"].as_f64().map_or(30.0, |ms| (ms / 1000.0 - seconds).abs());
        Some(((off * 10.0) as i64, rt != t))
    };
    let best = v["results"].as_array()?.iter().filter_map(|r| Some((score(r)?, r))).min_by_key(|x| x.0)?;
    sized(best.1["artworkUrl100"].as_str()?, "400x400bb.jpg")
}
fn sized(address: &str, size: &str) -> Option<String> {
    let (rest, _) = address.rsplit_once('/')?;
    // Nothing is fetched from anywhere else, whatever the answer says.
    let host = rest.strip_prefix("https://")?.split('/').next()?;
    host.ends_with(".mzstatic.com").then(|| format!("{rest}/{size}"))
}
/// Which app this is; the phone says only what it is called.
pub fn player(name: &str) -> Option<&'static str> {
    Some(match name.trim() {
        "Music" | "Muzyka" | "Apple Music" => "com.apple.Music",
        "Podcasts" | "Podcasty" => "com.apple.podcasts",
        "Safari" => "com.apple.mobilesafari",
        "Spotify" => "com.spotify.client",
        "YouTube" => "com.google.ios.youtube",
        "YouTube Music" => "com.google.ios.youtubemusic",
        "SoundCloud" => "com.soundcloud.TouchApp",
        "TIDAL" => "com.aspiro.TIDAL",
        "Deezer" => "com.deezer.Deezer",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_right_cover() {
        let j = r#"{"results":[
            {"trackName":"One More Time (12 Mix)","artistName":"Daft Punk","trackTimeMillis":480040,"artworkUrl100":"https://is1-ssl.mzstatic.com/a/100x100bb.jpg"},
            {"trackName":"One More Time","artistName":"Daft Punk","trackTimeMillis":320357,"artworkUrl100":"https://is1-ssl.mzstatic.com/b/100x100bb.jpg"}]}"#;
        assert_eq!(song(j, "One more time", "Daft Punk", 320.0).unwrap(), "https://is1-ssl.mzstatic.com/b/400x400bb.jpg");
        assert_eq!(song(j, "Around the World", "Daft Punk", 320.0), None);
        assert_eq!(song(j, "One More Time", "Somebody Else", 320.0), None);
        assert_eq!(song("nonsense", "a", "b", 1.0), None);
    }
    #[test]
    fn only_from_apple() {
        let j = |u: &str| format!(r#"{{"results":[{{"artworkUrl512":"{u}"}}]}}"#);
        assert_eq!(app(&j("https://is1-ssl.mzstatic.com/x.png/512x512bb.jpg")).unwrap(), "https://is1-ssl.mzstatic.com/x.png/128x128bb.png");
        assert_eq!(app(&j("https://example.com/x/512.jpg")), None);
        assert_eq!(app(&j("http://is1-ssl.mzstatic.com/x/512.jpg")), None);
        assert_eq!(app(r#"{"results":[]}"#), None);
    }
}
