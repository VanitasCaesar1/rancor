//! Tells Windows that a song is playing, without a sound: for trying what shows it.
//! `cargo run -p rancor-platform --example silent_song -- "Title" "Artist" <length> <position> <seconds to stay>`
use windows::core::*;
use windows::Foundation::TimeSpan;
use windows::Media::Playback::MediaPlayer;
use windows::Media::*;

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let word = |i: usize, or: &str| a.get(i).cloned().unwrap_or(or.into());
    let secs = |i: usize, or: f64| TimeSpan { Duration: (a.get(i).and_then(|s| s.parse::<f64>().ok()).unwrap_or(or) * 1e7) as i64 };
    let p = MediaPlayer::new()?;
    p.CommandManager()?.SetIsEnabled(false)?;
    let c = p.SystemMediaTransportControls()?;
    c.SetIsEnabled(true)?;
    c.SetIsPlayEnabled(true)?;
    c.SetIsPauseEnabled(true)?;
    let d = c.DisplayUpdater()?;
    d.SetType(MediaPlaybackType::Music)?;
    d.MusicProperties()?.SetTitle(&HSTRING::from(word(0, "Bohemian Rhapsody")))?;
    d.MusicProperties()?.SetArtist(&HSTRING::from(word(1, "Queen")))?;
    d.Update()?;
    c.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    let t = SystemMediaTransportControlsTimelineProperties::new()?;
    t.SetEndTime(secs(2, 355.0))?;
    t.SetMaxSeekTime(secs(2, 355.0))?;
    t.SetPosition(secs(3, 0.0))?;
    c.UpdateTimelineProperties(&t)?;
    std::thread::sleep(std::time::Duration::from_secs_f64(secs(4, 30.0).Duration as f64 / 1e7));
    Ok(())
}
