//! What opens which files. An app may say what it can open; which one does is the user's choice, made in Windows.
use crate::util::*;
use std::path::Path;
use windows::core::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pictures,
    Pdf,
    Videos,
    Music,
    Text,
}
impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Pictures, Kind::Pdf, Kind::Videos, Kind::Music, Kind::Text];
    /// The first one stands for all of them.
    pub fn endings(self) -> &'static [&'static str] {
        match self {
            Kind::Pictures => &["jpg", "png", "jpeg", "jfif", "gif", "bmp", "webp", "heic", "heif", "avif", "tif", "tiff", "ico"],
            Kind::Pdf => &["pdf"],
            Kind::Videos => &["mp4", "mov", "mkv", "avi", "webm", "wmv", "m4v", "mpg", "mpeg", "3gp"],
            Kind::Music => &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma", "aiff"],
            Kind::Text => &["txt", "md", "log"],
        }
    }
    fn id(self) -> String {
        format!("Rancor.{self:?}")
    }
}

const NAME: &str = "Rancor";
const APPS: &str = r"Software\RegisteredApplications";
const OURS: &str = r"Software\Rancor";
const CAN: &str = r"Software\Rancor\Capabilities";
const CLASSES: &str = r"Software\Classes";

/// What opens each kind now, by name, and whether that is us.
pub fn look() -> Vec<(Kind, String, bool)> {
    let one = |k: &Kind| {
        let id = ask(ASSOCSTR_PROGID, k.endings()[0]);
        // Without a program Windows gives the name of its question for one.
        let name = if ask(ASSOCSTR_EXECUTABLE, k.endings()[0]).to_lowercase().ends_with("openwith.exe") { String::new() } else { ask(ASSOCSTR_FRIENDLYAPPNAME, k.endings()[0]) };
        (*k, name, id == k.id())
    };
    Kind::ALL.iter().map(one).collect()
}
fn ask(what: ASSOCSTR, ending: &str) -> String {
    let (mut b, mut n) = ([0u16; 260], 260);
    let ok = unsafe { AssocQueryStringW(ASSOCF_NOTRUNCATE, what, &HSTRING::from(format!(".{ending}")), None, Some(PWSTR(b.as_mut_ptr())), &mut n) }.is_ok();
    if ok {
        text(&b)
    } else {
        String::new()
    }
}

/// Tell Windows what we can open, `about` in a few words. From then on it offers us.
pub fn register(exe: &Path, about: &str) -> Result<()> {
    let u = HKEY_CURRENT_USER;
    let exe = exe.display();
    for k in Kind::ALL {
        let c = format!(r"{CLASSES}\{}", k.id());
        reg_set_text(u, &c, "", NAME)?;
        reg_set_text(u, &format!(r"{c}\DefaultIcon"), "", &format!("\"{exe}\",0"))?;
        reg_set_text(u, &format!(r"{c}\shell\open\command"), "", &format!("\"{exe}\" --preview \"%1\""))?;
        for e in k.endings() {
            reg_set_text(u, &format!(r"{CAN}\FileAssociations"), &format!(".{e}"), &k.id())?;
        }
    }
    reg_set_text(u, CAN, "ApplicationName", NAME)?;
    reg_set_text(u, CAN, "ApplicationDescription", about)?;
    reg_set_text(u, CAN, "ApplicationIcon", &format!("\"{exe}\",0"))?;
    reg_set_text(u, APPS, NAME, CAN)?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}
pub fn registered() -> bool {
    reg_text(HKEY_CURRENT_USER, APPS, NAME).is_some()
}
pub fn forget() {
    if !registered() {
        return;
    }
    let u = HKEY_CURRENT_USER;
    reg_delete(u, APPS, NAME);
    reg_delete_tree(u, OURS);
    for k in Kind::ALL {
        reg_delete_tree(u, &format!(r"{CLASSES}\{}", k.id()));
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}
/// Where in Windows the choice is made.
pub fn page() -> String {
    format!("ms-settings:defaultapps?registeredAppUser={NAME}")
}

/// Folders and disks, by what Windows calls them.
const PLACES: [&str; 2] = ["Directory", "Drive"];
const VERB: &str = "rancor";
fn shell(place: &str) -> String {
    format!(r"{CLASSES}\{place}\shell")
}
/// Folders open in Files instead of Explorer, in all programs, until `folders_back`.
pub fn folders(exe: &Path, label: &str) -> Result<()> {
    let u = HKEY_CURRENT_USER;
    let line = format!("\"{}\" --files \"%1\"", exe.display());
    for p in PLACES {
        let s = shell(p);
        let command = format!(r"{s}\{VERB}\command");
        if reg_text(u, &s, "").as_deref() == Some(VERB) && reg_text(u, &command, "").as_ref() == Some(&line) {
            continue;
        }
        let old = reg_text(u, &s, "");
        if old.as_deref() != Some(VERB) {
            if let Some(o) = old {
                reg_set_text(u, &s, "BeforeRancor", &o)?;
            }
        }
        reg_set_text(u, &command, "", &line)?;
        reg_set_text(u, &format!(r"{s}\{VERB}"), "", label)?;
        reg_set_text(u, &s, "", VERB)?;
    }
    Ok(())
}
pub fn folders_back() {
    let u = HKEY_CURRENT_USER;
    for p in PLACES {
        let s = shell(p);
        if reg_text(u, &s, "").as_deref() == Some(VERB) {
            match reg_text(u, &s, "BeforeRancor") {
                Some(o) => {
                    let _ = reg_set_text(u, &s, "", &o);
                }
                None => reg_delete(u, &s, ""),
            }
            reg_delete(u, &s, "BeforeRancor");
        }
        if reg_text(u, &format!(r"{s}\{VERB}\command"), "").is_some() {
            reg_delete_tree(u, &format!(r"{s}\{VERB}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_ending_belongs_to_one_kind() {
        let mut v: Vec<_> = Kind::ALL.iter().flat_map(|k| k.endings()).collect();
        let n = v.len();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), n);
    }
}
