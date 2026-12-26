//! What Windows does without being asked: ads, suggestions, news, work in the background. All of it are switches of
//! Windows itself. What they were before is written down first, so that each can be put back exactly.
use crate::helper::{self, Job};
use crate::util::{data_dir, hwnd};
use std::collections::BTreeMap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Junk {
    /// Recommendations in Start.
    Start,
    /// Apps that appear without having been installed.
    Apps,
    /// "Finish setting up your device" and the like.
    Tips,
    /// In the settings and in Explorer.
    Hints,
    Lock,
    /// Ads chosen by what one does.
    Ads,
    /// Games recorded in the background.
    Games,
    /// Results from the web in the search of Windows.
    Web,
    /// The board with news and weather.
    News,
    /// Edge, running when nobody has opened it.
    Edge,
    /// Updates handed on to other computers.
    Peers,
    /// Pictures of the screen for Recall.
    Recall,
}
impl Junk {
    pub const ALL: [Junk; 12] = [Junk::Start, Junk::Apps, Junk::Tips, Junk::Hints, Junk::Lock, Junk::Ads, Junk::Games, Junk::Web, Junk::News, Junk::Edge, Junk::Peers, Junk::Recall];
    /// Windows wants an administrator for these.
    pub fn admin(self) -> bool {
        values(self).iter().any(|v| v.at != At::User)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    User,
    /// Belongs to the user, but only an administrator writes there.
    Rules,
    Machine,
}
struct Value {
    at: At,
    path: &'static str,
    name: &'static str,
    off: u32,
}
const fn v(at: At, path: &'static str, name: &'static str, off: u32) -> Value {
    Value { at, path, name, off }
}
const CONTENT: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

fn values(j: Junk) -> &'static [Value] {
    use At::*;
    match j {
        Junk::Start => {
            const V: [Value; 4] = [
                v(User, ADVANCED, "Start_IrisRecommendations", 0),
                v(User, ADVANCED, "Start_AccountNotifications", 0),
                v(User, CONTENT, "SubscribedContent-338388Enabled", 0),
                v(User, CONTENT, "SystemPaneSuggestionsEnabled", 0),
            ];
            &V
        }
        Junk::Apps => {
            const V: [Value; 3] = [v(User, CONTENT, "SilentInstalledAppsEnabled", 0), v(User, CONTENT, "PreInstalledAppsEnabled", 0), v(User, CONTENT, "OemPreInstalledAppsEnabled", 0)];
            &V
        }
        Junk::Tips => {
            const V: [Value; 4] = [
                v(User, CONTENT, "SubscribedContent-338389Enabled", 0),
                v(User, CONTENT, "SubscribedContent-310093Enabled", 0),
                v(User, CONTENT, "SoftLandingEnabled", 0),
                v(User, r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", 0),
            ];
            &V
        }
        Junk::Hints => {
            const V: [Value; 4] = [
                v(User, CONTENT, "SubscribedContent-338393Enabled", 0),
                v(User, CONTENT, "SubscribedContent-353694Enabled", 0),
                v(User, CONTENT, "SubscribedContent-353696Enabled", 0),
                v(User, ADVANCED, "ShowSyncProviderNotifications", 0),
            ];
            &V
        }
        Junk::Lock => {
            const V: [Value; 2] = [v(User, CONTENT, "RotatingLockScreenOverlayEnabled", 0), v(User, CONTENT, "SubscribedContent-338387Enabled", 0)];
            &V
        }
        Junk::Ads => {
            const V: [Value; 3] = [
                v(User, r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", 0),
                v(User, r"Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", 0),
                v(User, r"Control Panel\International\User Profile", "HttpAcceptLanguageOptOut", 1),
            ];
            &V
        }
        Junk::Games => {
            const V: [Value; 2] = [v(User, r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", 0), v(User, r"System\GameConfigStore", "GameDVR_Enabled", 0)];
            &V
        }
        Junk::Web => {
            const V: [Value; 3] = [
                v(User, r"Software\Microsoft\Windows\CurrentVersion\Search", "BingSearchEnabled", 0),
                v(User, r"Software\Microsoft\Windows\CurrentVersion\SearchSettings", "IsDynamicSearchBoxEnabled", 0),
                v(Rules, r"Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", 1),
            ];
            &V
        }
        Junk::News => {
            const V: [Value; 1] = [v(Machine, r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests", 0)];
            &V
        }
        Junk::Edge => {
            const V: [Value; 2] = [v(Machine, r"SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled", 0), v(Machine, r"SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled", 0)];
            &V
        }
        Junk::Peers => {
            const V: [Value; 1] = [v(Machine, r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", 0)];
            &V
        }
        Junk::Recall => {
            const V: [Value; 1] = [v(Machine, r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis", 1)];
            &V
        }
    }
}

/// A value as the registry has it: its kind and its bytes, or nothing.
pub type Raw = Option<(u32, Vec<u8>)>;

fn read(root: HKEY, path: &str, name: &str) -> Raw {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    unsafe {
        let (mut kind, mut n) = (REG_VALUE_TYPE(0), 0u32);
        let how = RRF_RT_ANY | RRF_NOEXPAND;
        RegGetValueW(root, &path, &name, how, Some(&mut kind), None, Some(&mut n)).ok().ok()?;
        let mut v = vec![0u8; n as usize];
        RegGetValueW(root, &path, &name, how, Some(&mut kind), Some(v.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        v.truncate(n as usize);
        Some((kind.0, v))
    }
}
fn write(root: HKEY, path: &str, name: &str, to: &Raw) -> bool {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    unsafe {
        match to {
            Some((kind, v)) => RegSetKeyValueW(root, &path, &name, *kind, Some(v.as_ptr() as _), v.len() as u32).is_ok(),
            None => matches!(RegDeleteKeyValueW(root, &path, &name), ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND),
        }
    }
}
fn now(x: &Value) -> Raw {
    read(if x.at == At::Machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER }, x.path, x.name)
}
fn off(x: &Value) -> Raw {
    Some((REG_DWORD.0, x.off.to_le_bytes().to_vec()))
}

/// Does Windows do it?
pub fn on(j: Junk) -> bool {
    values(j).iter().any(|x| now(x) != off(x))
}

fn note() -> std::path::PathBuf {
    data_dir().join("tidy.txt")
}
type Kept = BTreeMap<String, Raw>;
fn key(x: &Value) -> String {
    format!("{:?} {}\\{}", x.at, x.path, x.name)
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len().is_multiple_of(2) && s.is_ascii()).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect())?
}
/// `4 01000000`, or `-` for nothing.
pub(crate) fn say(r: &Raw) -> String {
    r.as_ref().map_or("-".into(), |(k, v)| format!("{k} {}", hex(v)))
}
pub(crate) fn hear(s: &str) -> Option<Raw> {
    if s == "-" {
        return Some(None);
    }
    let (k, v) = s.split_once(' ').unwrap_or((s, ""));
    Some(Some((k.parse().ok()?, unhex(v)?)))
}
fn kept() -> Kept {
    let t = std::fs::read_to_string(note()).unwrap_or_default();
    t.lines().filter_map(|l| l.split_once('\t')).filter_map(|(k, v)| Some((k.to_string(), hear(v)?))).collect()
}
fn keep(k: &Kept) -> bool {
    if k.is_empty() {
        let _ = std::fs::remove_file(note());
        return true;
    }
    let t: String = k.iter().map(|(k, v)| format!("{k}\t{}\n", say(v))).collect();
    rancor_core::store::write_atomic(&note(), t.as_bytes()).is_ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Off,
    On,
    /// As it was before we touched it, on or off.
    Back,
}
/// What a value is to become, if anything. `old`: what it was before we touched it, when we have.
fn aim(is: &Raw, off: &Raw, old: Option<&Raw>, to: To) -> Option<Raw> {
    let n = match to {
        To::Off => off.clone(),
        To::On if is != off => return None,
        // Windows does it by itself when nothing is said.
        To::On => old.filter(|o| *o != off).cloned().unwrap_or(None),
        To::Back => old?.clone(),
    };
    (n != *is).then_some(n)
}

/// Switch several of them. Those that need an administrator are asked for together, once. `false` when some stayed as
/// they were.
pub fn set(all: &[Junk], to: To) -> bool {
    let mut k = kept();
    let mut jobs = vec![];
    for j in all {
        for (n, x) in values(*j).iter().enumerate() {
            let is = now(x);
            if let Some(new) = aim(&is, &off(x), k.get(&key(x)), to) {
                // The first one counts, however often it changes after that.
                k.entry(key(x)).or_insert(is);
                jobs.push((*j, n, x, new));
            }
        }
    }
    // What was there is safe before anything changes.
    if !keep(&k) {
        return false;
    }
    let mut ok = true;
    let mut asked = vec![];
    for (j, n, x, new) in &jobs {
        if x.at == At::User {
            ok &= write(HKEY_CURRENT_USER, x.path, x.name, new);
        } else {
            asked.push(Job::Tidy(Junk::ALL.iter().position(|a| a == j).unwrap_or(0), *n, new.clone()));
        }
    }
    if !asked.is_empty() {
        ok &= helper::ask(&asked);
    }
    // Only what is as it was is forgotten.
    for x in all.iter().flat_map(|j| values(*j)) {
        if k.get(&key(x)) == Some(&now(x)) {
            k.remove(&key(x));
        }
    }
    let ok = keep(&k) && ok;
    tell();
    ok
}
/// Whether anything was changed by us.
pub fn changed() -> bool {
    note().exists()
}
/// For the helper: `sid` is the user whose rules they are. It writes these values and no others.
pub(crate) fn write_for(sid: &str, j: usize, n: usize, to: &Raw) -> bool {
    let Some(x) = Junk::ALL.get(j).and_then(|j| values(*j).get(n)) else { return false };
    match x.at {
        At::User => false,
        At::Machine => write(HKEY_LOCAL_MACHINE, x.path, x.name, to),
        At::Rules => write(HKEY_USERS, &format!("{sid}\\{}", x.path), x.name, to),
    }
}
fn tell() {
    for area in [w!("Policy"), w!("ImmersiveColorSet")] {
        unsafe {
            let _ = SendMessageTimeoutW(hwnd(HWND_BROADCAST.0 as isize), WM_SETTINGCHANGE, WPARAM(0), LPARAM(area.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_was_there_can_be_written_down() {
        for r in [None, Some((4, vec![1, 0, 0, 0])), Some((1, vec![])), Some((3, vec![255, 16]))] {
            assert_eq!(hear(&say(&r)), Some(r));
        }
        assert_eq!(hear("4 0"), None);
        assert_eq!(hear("x 00"), None);
    }
    #[test]
    fn values_come_back_as_they_were() {
        let path = r"Software\RancorTest\Tidy";
        for old in [None, Some((REG_DWORD.0, vec![1, 0, 0, 0])), Some((REG_SZ.0, "x\0".encode_utf16().flat_map(|u| u.to_le_bytes()).collect()))] {
            assert!(write(HKEY_CURRENT_USER, path, "a", &old));
            assert_eq!(read(HKEY_CURRENT_USER, path, "a"), old);
            assert!(write(HKEY_CURRENT_USER, path, "a", &Some((REG_DWORD.0, vec![0; 4]))));
            assert!(write(HKEY_CURRENT_USER, path, "a", &old));
            assert_eq!(read(HKEY_CURRENT_USER, path, "a"), old);
        }
        crate::util::reg_delete_tree(HKEY_CURRENT_USER, r"Software\RancorTest\Tidy");
    }
    #[test]
    fn it_goes_back_to_what_it_was() {
        let (off, on) = (Some((4, vec![0, 0, 0, 0])), Some((4, vec![1, 0, 0, 0])));
        // Whatever it was, and whatever is done to it in between.
        for was in [None, on.clone(), off.clone()] {
            for way in 0..81 {
                let (mut is, mut old) = (was.clone(), None);
                let mut w = way;
                for _ in 0..4 {
                    let to = [To::Off, To::On, To::Back][w % 3];
                    w /= 3;
                    if let Some(n) = aim(&is, &off, old.as_ref(), to) {
                        old.get_or_insert(is);
                        is = n;
                    }
                    match to {
                        To::Off => assert_eq!(is, off),
                        To::On => assert_ne!(is, off),
                        To::Back => assert_eq!(is, was),
                    }
                    if old.as_ref() == Some(&is) {
                        old = None;
                    }
                }
                if let Some(n) = aim(&is, &off, old.as_ref(), To::Back) {
                    is = n;
                }
                assert_eq!(is, was, "{way}");
            }
        }
    }
    #[test]
    fn nothing_is_named_twice() {
        let mut all: Vec<String> = Junk::ALL.iter().flat_map(|j| values(*j)).map(key).collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
        assert!(Junk::News.admin() && Junk::Web.admin() && !Junk::Start.admin());
    }
    #[test]
    fn the_helper_does_not_touch_other_things() {
        assert!(!write_for("S-1-0", 0, 0, &None), "a value that needs no helper");
        assert!(!write_for("S-1-0", 99, 0, &None));
        assert!(!write_for("S-1-0", 8, 7, &None));
    }
}
