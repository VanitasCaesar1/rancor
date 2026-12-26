//! What comes when nobody has touched the computer for a while. Windows starts it by itself, on a desktop of its own,
//! and asks for the PIN afterwards; all of that stays with Windows. Here it is only told which program to start.
use crate::util::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const DESK: &str = r"Control Panel\Desktop";
const NAMES: [&str; 4] = ["SCRNSAVE.EXE", "ScreenSaveActive", "ScreenSaverIsSecure", "ScreenSaveTimeOut"];

fn note() -> std::path::PathBuf {
    data_dir().join("saver.txt")
}
fn read() -> Vec<Option<String>> {
    NAMES.iter().map(|n| reg_text(HKEY_CURRENT_USER, DESK, n)).collect()
}
fn write(v: &[Option<String>]) -> bool {
    let mut ok = true;
    for (n, v) in NAMES.iter().zip(v) {
        match v {
            Some(v) => ok &= reg_set_text(HKEY_CURRENT_USER, DESK, n, v).is_ok(),
            None => reg_delete(HKEY_CURRENT_USER, DESK, n),
        }
    }
    let number = |i: usize| v.get(i).cloned().flatten().and_then(|t| t.trim().parse::<u32>().ok());
    // The session goes on with what it read when it began until it is told.
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETSCREENSAVETIMEOUT, number(3).unwrap_or(900), None, Default::default());
        let _ = SystemParametersInfoW(SPI_SETSCREENSAVESECURE, number(2).unwrap_or(0), None, Default::default());
        let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, (number(1) != Some(0) && v[0].is_some()) as u32, None, Default::default());
    }
    ok
}

/// Have this program come after so many minutes. After it Windows asks who is there.
pub fn start(exe: &std::path::Path, minutes: u32) -> bool {
    let want = vec![Some(short_path(exe)), Some("1".into()), Some("1".into()), Some((minutes.max(1) * 60).to_string())];
    let now = read();
    if now == want {
        return true;
    }
    if !note().exists() {
        let t: String = now.iter().map(|v| v.as_ref().map_or("-\n".into(), |v| format!("={v}\n"))).collect();
        if rancor_core::store::write_atomic(&note(), t.as_bytes()).is_err() {
            return false;
        }
    }
    write(&want)
}
/// What was there before. Safe to call at any time, from any process.
pub fn restore() {
    let Ok(t) = std::fs::read_to_string(note()) else { return };
    let mut v: Vec<Option<String>> = t.lines().map(|l| l.strip_prefix('=').map(String::from)).collect();
    v.resize(NAMES.len(), None);
    write(&v);
    let _ = std::fs::remove_file(note());
}

/// The picture of the sign-in screen, which Windows shows after ours and for Win+L.
pub mod picture {
    use crate::util::data_dir;
    use windows::core::*;
    use windows::Storage::StorageFile;
    use windows::System::UserProfile::LockScreen;

    fn before() -> std::path::PathBuf {
        data_dir().join("sign-in.txt")
    }
    fn set(path: &str) -> Result<()> {
        let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
        LockScreen::SetImageFileAsync(&f)?.join()
    }
    /// The address of the one there is.
    pub fn now() -> String {
        LockScreen::OriginalImageFile().and_then(|u| u.AbsoluteUri()).map(|u| u.to_string()).unwrap_or_default()
    }
    /// The same as the desktop. Which one it was is kept.
    pub fn follow(path: &str) -> bool {
        if !before().exists() {
            let _ = rancor_core::store::write_atomic(&before(), now().as_bytes());
        }
        set(path).is_ok()
    }
    /// The one from before comes back, if it is still there.
    pub fn back() -> bool {
        let Ok(t) = std::fs::read_to_string(before()) else { return true };
        let _ = std::fs::remove_file(before());
        let path = path_of(&t);
        path.is_empty() || set(&path).is_ok()
    }
    fn path_of(t: &str) -> String {
        let path = t.strip_prefix("file:///").unwrap_or(t);
        // Letters that an address cannot have are numbers in it.
        windows::Foundation::Uri::UnescapeComponent(&HSTRING::from(path)).map(|p| p.to_string()).unwrap_or_default().replace('/', "\\")
    }
    #[cfg(test)]
    #[test]
    fn an_address_becomes_a_path() {
        assert_eq!(path_of("file:///C:/Users/Jan%20%C5%BB/a%23b.jpg"), r"C:\Users\Jan Ż\a#b.jpg");
        assert_eq!(path_of(""), "");
    }
}
