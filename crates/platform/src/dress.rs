//! The pointer and the sounds of Windows: which sets there are, and choosing one.
use crate::util::*;
use windows::core::HSTRING;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::Win32::UI::WindowsAndMessaging::*;

const POINTER: &str = r"Control Panel\Cursors";
const OWN: &str = r"Control Panel\Cursors\Schemes";
const SYSTEM: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Control Panel\Cursors\Schemes";
/// The one Windows comes with is not among the sets.
const PLAIN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Control Panel\Cursors\Default";
/// In the order in which a set lists them.
const ROLES: [&str; 17] =
    ["Arrow", "Help", "AppStarting", "Wait", "Crosshair", "IBeam", "NWPen", "No", "SizeNS", "SizeWE", "SizeNWSE", "SizeNESW", "SizeAll", "UpArrow", "Hand", "Pin", "Person"];

fn set_expand(path: &str, name: &str, value: &str) -> bool {
    let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(path), &HSTRING::from(name), REG_EXPAND_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2) }.is_ok()
}

/// What a name says that may stand in a file of Windows.
fn spell(n: String) -> String {
    let mut b = [0u16; 200];
    if n.starts_with('@') && unsafe { SHLoadIndirectString(&HSTRING::from(&n), &mut b, None) }.is_ok() {
        text(&b)
    } else {
        n
    }
}
fn plain() -> String {
    spell(reg_text(HKEY_LOCAL_MACHINE, PLAIN, "").unwrap_or_default())
}

/// The sets of pointers, and which is in use.
pub fn pointers() -> (Vec<String>, String) {
    let mut v: Vec<String> = [(HKEY_LOCAL_MACHINE, SYSTEM), (HKEY_CURRENT_USER, OWN)].into_iter().flat_map(|(r, p)| reg_values(r, p)).filter(|n| !n.is_empty()).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v.dedup();
    let own = plain();
    if !own.is_empty() && !own.starts_with('@') && !v.contains(&own) {
        v.insert(0, own);
    }
    (v, reg_text(HKEY_CURRENT_USER, POINTER, "").unwrap_or_default())
}
pub fn set_pointers(name: &str) -> bool {
    let (files, from): (Vec<String>, u32) = match (reg_text(HKEY_CURRENT_USER, OWN, name), reg_text(HKEY_LOCAL_MACHINE, SYSTEM, name)) {
        (Some(l), _) => (l.split(',').map(String::from).collect(), 1),
        (_, Some(l)) => (l.split(',').map(String::from).collect(), 2),
        _ if name == plain() => (ROLES.iter().map(|r| reg_text(HKEY_LOCAL_MACHINE, PLAIN, r).unwrap_or_default()).collect(), 2),
        _ => return false,
    };
    let mut files = files.iter();
    let mut ok = true;
    for r in ROLES {
        ok &= set_expand(POINTER, r, files.next().map_or("", |f| f.trim()));
    }
    ok &= reg_set_text(HKEY_CURRENT_USER, POINTER, "", name).is_ok() && reg_set_u32(HKEY_CURRENT_USER, POINTER, "Scheme Source", from).is_ok();
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SPIF_SENDCHANGE) }.is_ok() && ok
}

const SOUNDS: &str = r"AppEvents\Schemes";
/// The sets of sounds, by what Windows calls them inside and to the user, and which is in use.
pub fn sounds() -> (Vec<(String, String)>, String) {
    let u = HKEY_CURRENT_USER;
    let name = |id: &String| {
        let n = reg_text(u, &format!(r"{SOUNDS}\Names\{id}"), "").unwrap_or_default();
        let n = spell(n);
        if n.is_empty() {
            id.trim_start_matches('.').to_string()
        } else {
            n
        }
    };
    let v = reg_keys(u, &format!(r"{SOUNDS}\Names")).into_iter().map(|id| (id.clone(), name(&id))).collect();
    (v, reg_text(u, SOUNDS, "").unwrap_or_default())
}
pub fn set_sounds(id: &str) -> bool {
    let u = HKEY_CURRENT_USER;
    if reg_text(u, &format!(r"{SOUNDS}\Names\{id}"), "").is_none() {
        return false;
    }
    let mut ok = true;
    for app in reg_keys(u, &format!(r"{SOUNDS}\Apps")) {
        let app = format!(r"{SOUNDS}\Apps\{app}");
        for event in reg_keys(u, &app) {
            let e = format!(r"{app}\{event}");
            let sound = reg_text(u, &format!(r"{e}\{id}"), "");
            // What a set says nothing about is silent only in the silent one, and only where there was a sound.
            let quiet = || (id == ".None" && reg_text(u, &format!(r"{e}\.Current"), "").is_some_and(|s| !s.is_empty())).then(String::new);
            if let Some(s) = sound.or_else(quiet) {
                ok &= set_expand(&format!(r"{e}\.Current"), "", &s);
            }
        }
    }
    ok && reg_set_text(u, SOUNDS, "", id).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_are_sets_to_choose_from() {
        let (p, now) = pointers();
        assert!(p.len() > 3 && p.contains(&plain()), "{p:?}");
        assert!(!p.iter().any(|n| n.starts_with('@')) && (now.is_empty() || p.contains(&now)), "{now} is not in {p:?}");
        let (s, now) = sounds();
        assert!(s.iter().any(|x| x.0 == ".None"), "{s:?}");
        assert!(s.iter().all(|x| !x.1.is_empty() && !x.1.starts_with('@')), "{s:?}");
        assert!(!now.is_empty());
    }
}
