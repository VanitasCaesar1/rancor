//! What the camera sees, for a look in the mirror. Nothing is recorded or kept; the pictures go
//! straight to the screen.
use std::sync::mpsc::{channel, Sender};
use windows::core::{Interface, Result, HSTRING};
use windows::Media::Capture::Frames::{MediaFrameSourceGroup, MediaFrameSourceKind};
use windows::Media::Capture::{MediaCapture, MediaCaptureInitializationSettings, MediaCaptureSharingMode, MediaStreamType, StreamingCaptureMode};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::MediaPlayer;
use windows::Win32::Foundation::E_ACCESSDENIED;

/// On for as long as this lives.
pub struct Camera {
    pub player: MediaPlayer,
    _on: Sender<()>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Why {
    None,
    Denied,
}

impl Camera {
    /// Switches it on, which takes a moment. The thread that did it also switches it off.
    pub fn open(tell: impl FnOnce(std::result::Result<Camera, Why>) + Send + 'static) {
        crate::util::thread("camera", move || {
            let it = find().and_then(|f| f.map(|(group, id)| start(&group, &id)).transpose());
            let (player, capture) = match it {
                Ok(Some(x)) => x,
                Err(e) if e.code() == E_ACCESSDENIED => return tell(Err(Why::Denied)),
                _ => return tell(Err(Why::None)),
            };
            let (on, off) = channel();
            tell(Ok(Camera { player: player.clone(), _on: on }));
            let _ = off.recv();
            // Its light goes out only once both are closed.
            let _ = player.Close();
            let _ = capture.Close();
        });
    }
}

/// The first camera with colours. Those for face recognition have none.
pub fn find() -> Result<Option<(MediaFrameSourceGroup, HSTRING)>> {
    for g in MediaFrameSourceGroup::FindAllAsync()?.join()? {
        for i in g.SourceInfos()? {
            let shows = matches!(i.MediaStreamType()?, MediaStreamType::VideoPreview | MediaStreamType::VideoRecord);
            if shows && i.SourceKind()? == MediaFrameSourceKind::Color {
                return Ok(Some((g, i.Id()?)));
            }
        }
    }
    Ok(None)
}
fn start(group: &MediaFrameSourceGroup, id: &HSTRING) -> Result<(MediaPlayer, MediaCapture)> {
    let s = MediaCaptureInitializationSettings::new()?;
    s.SetSourceGroup(group)?;
    // Whoever is in a call keeps the camera; and without the microphone.
    s.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
    s.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
    let capture = MediaCapture::new()?;
    capture.InitializeWithSettingsAsync(&s)?.join()?;
    let source = MediaSource::CreateFromMediaFrameSource(&capture.FrameSources()?.Lookup(id)?)?;
    let player = MediaPlayer::new()?;
    player.CommandManager()?.SetIsEnabled(false)?;
    player.SetIsMuted(true)?;
    player.SetRealTimePlayback(true)?;
    player.SetSource(&source.cast::<windows::Media::Playback::IMediaPlaybackSource>()?)?;
    player.Play()?;
    Ok((player, capture))
}
