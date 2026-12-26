//! What Windows keeps in its own settings: screens, what starts by itself, mouse and keyboard, when to sleep, what this
//! computer is. Reading takes some milliseconds and changing may take longer, so both belong on another thread.
use crate::util::*;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Display {
    /// What Windows calls the output, `\\.\DISPLAY1`.
    pub id: String,
    /// What it says on the monitor.
    pub name: String,
    pub primary: bool,
    pub size: (u32, u32),
    pub hz: u32,
    /// What it can show, the largest first.
    pub sizes: Vec<(u32, u32)>,
    /// How often, at the size it has now.
    pub rates: Vec<u32>,
    pub scale: u32,
    pub scales: Vec<u32>,
    /// The scale Windows thinks is right for it.
    pub best: u32,
}
/// A program that starts with Windows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Startup {
    pub name: String,
    /// The program, as far as it can be told.
    pub exe: String,
    pub on: bool,
    /// Set for everybody who uses this computer; only an administrator changes it.
    pub shared: bool,
    pub key: String,
    pub folder: bool,
    /// Where Windows remembers whether it is on.
    pub list: String,
}
/// Minutes until the screen goes dark and the computer sleeps; 0 is never.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rest {
    pub screen: u32,
    pub sleep: u32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Input {
    /// 1–20.
    pub speed: u32,
    pub acceleration: bool,
    pub lines: u32,
    pub left_handed: bool,
    /// 0–31, and 0 (short) to 3 (long).
    pub repeat: u32,
    pub delay: u32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Computer {
    pub name: String,
    pub model: String,
    pub processor: String,
    pub graphics: Vec<String>,
    pub memory: u64,
    pub windows: String,
    pub build: String,
    /// Seconds since it was started.
    pub up: u64,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct System {
    pub displays: Vec<Display>,
    pub startup: Vec<Startup>,
    /// On the cable, on battery.
    pub rest: [Rest; 2],
    pub input: Input,
    pub computer: Computer,
    pub dark_apps: bool,
    /// What Windows does by itself, and whether it does.
    pub junk: Vec<(crate::tidy::Junk, bool)>,
    /// Whether any of that was changed by us.
    pub tidied: bool,
    /// What opens the common kinds of files, and whether that is us.
    pub opens: Vec<(crate::defaults::Kind, String, bool)>,
    /// Sets of pointers and of sounds (what they are called inside, and to the user), and which is in use.
    pub pointers: (Vec<String>, String),
    pub sounds: (Vec<(String, String)>, String),
}

/// Something to change.
#[derive(Clone, Debug)]
pub enum Do {
    /// Shows it at once, but Windows only remembers it after `Keep`.
    Mode(String, u32, u32, u32),
    Keep(String),
    Back(String),
    Scale(String, u32),
    Startup(Startup, bool),
    /// On battery? The new times.
    Rest(bool, Rest),
    Input(Input),
    Dark(bool),
    Tidy(Vec<crate::tidy::Junk>, crate::tidy::To),
    /// Offer ourselves for files, with a word about us, and show where to choose.
    Defaults(&'static str),
    Pointers(String),
    Sounds(String),
    Transparency(bool),
    Animations(bool),
}

pub fn look() -> System {
    System {
        displays: displays(),
        startup: startup(),
        rest: [rest(false), rest(true)],
        input: input(),
        computer: computer(),
        dark_apps: reg_u32(HKEY_CURRENT_USER, PERSONALIZE, "AppsUseLightTheme") == Some(0),
        junk: crate::tidy::Junk::ALL.iter().map(|j| (*j, crate::tidy::on(*j))).collect(),
        tidied: crate::tidy::changed(),
        opens: crate::defaults::look(),
        pointers: crate::dress::pointers(),
        sounds: crate::dress::sounds(),
    }
}
/// `false`: Windows did not take it.
pub fn change(d: &Do) -> bool {
    match d {
        Do::Mode(id, w, h, hz) => set_mode(id, *w, *h, *hz, CDS_TYPE(0)),
        Do::Keep(id) => current(id).is_some_and(|m| set_mode(id, m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency, CDS_UPDATEREGISTRY)),
        Do::Back(id) => unsafe { ChangeDisplaySettingsExW(&HSTRING::from(id), None, None, CDS_TYPE(0), None) == DISP_CHANGE_SUCCESSFUL },
        Do::Scale(id, s) => set_scale(id, *s),
        Do::Startup(s, on) => approve(s, *on),
        Do::Rest(battery, r) => set_rest(*battery, *r),
        Do::Input(i) => set_input(i),
        Do::Tidy(all, to) => crate::tidy::set(all, *to),
        Do::Defaults(about) => std::env::current_exe().is_ok_and(|e| crate::defaults::register(&e, about).is_ok()) && run(&crate::defaults::page(), "", false),
        Do::Dark(on) => {
            let light = !*on as u32;
            let ok = reg_set_u32(HKEY_CURRENT_USER, PERSONALIZE, "AppsUseLightTheme", light).is_ok() && reg_set_u32(HKEY_CURRENT_USER, PERSONALIZE, "SystemUsesLightTheme", light).is_ok();
            tell("ImmersiveColorSet");
            ok
        }
        Do::Pointers(name) => crate::dress::set_pointers(name),
        Do::Sounds(id) => crate::dress::set_sounds(id),
        Do::Transparency(on) => {
            let ok = reg_set_u32(HKEY_CURRENT_USER, PERSONALIZE, "EnableTransparency", *on as u32).is_ok();
            tell("ImmersiveColorSet");
            ok
        }
        Do::Animations(on) => unsafe {
            let mut a = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: *on as i32 };
            let _ = SystemParametersInfoW(SPI_SETANIMATION, a.cbSize, Some(&mut a as *mut _ as _), SAVE);
            SystemParametersInfoW(SPI_SETCLIENTAREAANIMATION, 0, Some(*on as usize as _), SAVE).is_ok()
        },
    }
}
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const SAVE: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(3);

/// Every window hears that a setting is different. One that hangs is not waited for.
fn tell(what: &str) {
    let what = HSTRING::from(what);
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}

// Screens.

const SCALES: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
/// Not documented, but what Windows' own settings use, and unchanged since Windows 8.1. The numbers count steps from the
/// recommended scale.
#[repr(C)]
#[derive(Default)]
struct ScaleOf {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    least: i32,
    now: i32,
    most: i32,
}
#[repr(C)]
struct SetScale {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    to: i32,
}

struct Path_ {
    gdi: String,
    name: String,
    adapter: LUID,
    source: u32,
}
fn paths() -> Vec<Path_> {
    unsafe {
        let (mut n, mut m) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n, &mut m).is_err() {
            return vec![];
        }
        let (mut p, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize]);
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut n, p.as_mut_ptr(), &mut m, modes.as_mut_ptr(), None).is_err() {
            return vec![];
        }
        p.truncate(n as usize);
        p.iter()
            .map(|p| {
                let head = |t, size: usize, id| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: t, size: size as u32, adapterId: p.sourceInfo.adapterId, id };
                let mut s =
                    DISPLAYCONFIG_SOURCE_DEVICE_NAME { header: head(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(), p.sourceInfo.id), ..Default::default() };
                DisplayConfigGetDeviceInfo(&mut s.header);
                let mut t =
                    DISPLAYCONFIG_TARGET_DEVICE_NAME { header: head(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(), p.targetInfo.id), ..Default::default() };
                DisplayConfigGetDeviceInfo(&mut t.header);
                Path_ { gdi: text(&s.viewGdiDeviceName), name: text(&t.monitorFriendlyDeviceName), adapter: p.sourceInfo.adapterId, source: p.sourceInfo.id }
            })
            .collect()
    }
}
impl Path_ {
    fn head(&self, kind: i32, size: usize) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
        DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind), size: size as u32, adapterId: self.adapter, id: self.source }
    }
    fn scale(&self) -> Option<ScaleOf> {
        let mut s = ScaleOf { header: self.head(-3, size_of::<ScaleOf>()), ..Default::default() };
        (unsafe { DisplayConfigGetDeviceInfo(&mut s.header) } == 0).then_some(s)
    }
}
/// The scales on offer, the one in use and the recommended one.
fn scales(s: &ScaleOf) -> (Vec<u32>, u32, u32) {
    let at = |i: i32| SCALES[(i - s.least).clamp(0, SCALES.len() as i32 - 1) as usize];
    let last = (s.most - s.least).clamp(0, SCALES.len() as i32 - 1) as usize;
    (SCALES[..=last].to_vec(), at(s.now.clamp(s.least, s.most)), at(0))
}
fn set_scale(id: &str, to: u32) -> bool {
    let all = paths();
    let Some(p) = all.iter().find(|p| p.gdi == id) else { return false };
    let (Some(s), Some(i)) = (p.scale(), SCALES.iter().position(|x| *x == to)) else { return false };
    let set = SetScale { header: p.head(-4, size_of::<SetScale>()), to: i as i32 + s.least };
    unsafe { DisplayConfigSetDeviceInfo(&set.header) == 0 }
}
/// Would glass that blurs everything behind it, at every frame, be too much to ask of this computer?
/// Graphics that share the memory of the processor manage a normal screen, but not one with many or fast pixels.
pub fn modest() -> bool {
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    const GB: u64 = 1 << 30;
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() && m.ullTotalPhys < 7 * GB {
        return true;
    }
    let Ok(all) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return false };
    (0..).map_while(|i| unsafe { all.EnumAdapters1(i) }.ok()).any(|a| {
        // Only the one the screen is connected to counts: that is where the desktop is put together.
        let own = unsafe { a.GetDesc1() }.map_or(0, |d| d.DedicatedVideoMemory as u64);
        let pixels = |o: IDXGIOutput| {
            let d = unsafe { o.GetDesc() }.ok()?;
            let m = current(String::from_utf16_lossy(&d.DeviceName).trim_end_matches('\0'))?;
            Some(m.dmPelsWidth as u64 * m.dmPelsHeight as u64 * m.dmDisplayFrequency as u64)
        };
        let most: u64 = (0..).map_while(|i| unsafe { a.EnumOutputs(i) }.ok()).filter_map(pixels).sum();
        // 1920 by 1080 at 100 times a second.
        own < GB && most > 1920 * 1080 * 100
    })
}
fn current(id: &str) -> Option<DEVMODEW> {
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsW(&HSTRING::from(id), ENUM_CURRENT_SETTINGS, &mut m) }.as_bool().then_some(m)
}
fn set_mode(id: &str, w: u32, h: u32, hz: u32, how: CDS_TYPE) -> bool {
    let id = HSTRING::from(id);
    let m =
        DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, dmPelsWidth: w, dmPelsHeight: h, dmDisplayFrequency: hz, dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY, ..Default::default() };
    unsafe { ChangeDisplaySettingsExW(&id, Some(&m), None, CDS_TEST, None) == DISP_CHANGE_SUCCESSFUL && ChangeDisplaySettingsExW(&id, Some(&m), None, how, None) == DISP_CHANGE_SUCCESSFUL }
}
fn displays() -> Vec<Display> {
    let paths = paths();
    let first = monitors();
    let mut out: Vec<Display> = vec![];
    for p in &paths {
        // Two screens that show the same are one here.
        if out.iter().any(|d| d.id == p.gdi) {
            continue;
        }
        let Some(now) = current(&p.gdi) else { continue };
        let (mut sizes, mut rates) = (vec![], vec![]);
        let id = HSTRING::from(&p.gdi);
        let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let mut i = 0;
        while unsafe { EnumDisplaySettingsW(&id, ENUM_DISPLAY_SETTINGS_MODE(i), &mut m) }.as_bool() {
            i += 1;
            let s = (m.dmPelsWidth, m.dmPelsHeight);
            if s.1 >= 720 && !sizes.contains(&s) {
                sizes.push(s);
            }
            if s == (now.dmPelsWidth, now.dmPelsHeight) && !rates.contains(&m.dmDisplayFrequency) {
                rates.push(m.dmDisplayFrequency);
            }
        }
        sizes.sort_by_key(|s| std::cmp::Reverse((s.0 * s.1, s.0)));
        rates.sort_by_key(|r| std::cmp::Reverse(*r));
        let (scales, scale, best) = p.scale().map_or((vec![100], 100, 100), |s| scales(&s));
        out.push(Display {
            primary: first.iter().any(|f| f.primary && f.name == p.gdi),
            id: p.gdi.clone(),
            name: p.name.clone(),
            size: (now.dmPelsWidth, now.dmPelsHeight),
            hz: now.dmDisplayFrequency,
            sizes,
            rates,
            scale,
            scales,
            best,
        });
    }
    out.sort_by_key(|d| !d.primary);
    out
}

// What starts by itself.

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// The program in a command line, with or without quotes.
pub fn program(line: &str) -> String {
    let l = line.trim();
    if let Some(r) = l.strip_prefix('"') {
        return r.split('"').next().unwrap_or(r).into();
    }
    // Without quotes it may still have spaces; the name ends with the first ending of a program.
    let low = l.to_ascii_lowercase();
    match low.find(".exe") {
        Some(i) => l[..i + 4].into(),
        None => l.split(' ').next().unwrap_or(l).into(),
    }
}
/// Windows keeps a note about each of them; the first bit says whether it was switched off.
fn approved(root: HKEY, list: &str, key: &str) -> bool {
    reg_bytes(root, &format!(r"{APPROVED}\{list}"), key).and_then(|b| b.first().copied()).is_none_or(|b| b & 1 == 0)
}
fn startup() -> Vec<Startup> {
    let mut out: Vec<Startup> = vec![];
    for (root, path, list, shared) in [(HKEY_CURRENT_USER, RUN, "Run", false), (HKEY_LOCAL_MACHINE, RUN, "Run", true), (HKEY_LOCAL_MACHINE, RUN32, "Run32", true)] {
        for key in reg_values(root, path) {
            let exe = program(&expand(&reg_text(root, path, &key).unwrap_or_default()));
            if exe.is_empty() {
                continue;
            }
            out.push(Startup { name: nice(&key, &exe), on: approved(root, list, &key), exe, shared, key, folder: false, list: list.into() });
        }
    }
    for (var, root, shared) in [("APPDATA", HKEY_CURRENT_USER, false), ("PROGRAMDATA", HKEY_LOCAL_MACHINE, true)] {
        let Some(base) = std::env::var_os(var) else { continue };
        let dir = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let key = e.file_name().to_string_lossy().into_owned();
            if key.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let exe = e.path().to_string_lossy().into_owned();
            out.push(Startup { name: file_stem(&exe), on: approved(root, "StartupFolder", &key), exe, shared, key, folder: true, list: "StartupFolder".into() });
        }
    }
    out.sort_by_key(|s| (s.shared, s.name.to_lowercase()));
    out
}
/// Which of them starts an app when the user signs in. `target` is its program.
fn login(name: &str, target: &str) -> Option<Startup> {
    let same = |s: &Startup| {
        if s.folder {
            s.name.eq_ignore_ascii_case(&file_name(name)) || !target.is_empty() && crate::apps::link_target(&s.exe).is_some_and(|t| t.eq_ignore_ascii_case(target))
        } else {
            !target.is_empty() && s.exe.eq_ignore_ascii_case(target)
        }
    };
    let all: Vec<Startup> = startup().into_iter().filter(|s| !s.shared && same(s)).collect();
    all.iter().find(|s| s.on).or(all.first()).cloned()
}
fn file_name(name: &str) -> String {
    name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).collect::<String>().trim().into()
}
pub fn at_login(name: &str, target: &str) -> bool {
    login(name, target).is_some_and(|s| s.on)
}
/// Start an app when the user signs in, or no longer. One that has an entry of its own keeps it, switched on or off.
pub fn set_login(id: &str, name: &str, target: &str, on: bool) -> bool {
    let is = login(name, target);
    let own = |s: &Startup| s.folder && crate::apps::link_target(&s.exe).is_some_and(|t| t.to_lowercase().ends_with("\\explorer.exe"));
    match is {
        Some(s) if !on && own(&s) => std::fs::remove_file(&s.exe).is_ok(),
        Some(s) => approve(&s, on),
        None if !on => true,
        None => {
            let Some(base) = std::env::var_os("APPDATA") else { return false };
            let name = file_name(name);
            let at = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Startup").join(format!("{name}.lnk"));
            let windows = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
            let done = if id.contains(":\\") {
                crate::apps::write_link(&at, id, "", &name, None)
            } else {
                crate::apps::write_link(&at, &format!(r"{windows}\explorer.exe"), &format!(r"shell:AppsFolder\{id}"), &name, None)
            };
            done.is_ok()
        }
    }
}
/// Many programs register under a name nobody has ever seen, with a number at the end.
fn nice(key: &str, exe: &str) -> String {
    let odd = key.contains('.') || key.contains('_') || key.len() > 28;
    if odd {
        file_stem(exe)
    } else {
        key.into()
    }
}
fn approve(s: &Startup, on: bool) -> bool {
    if s.shared {
        return crate::helper::ask(&[crate::helper::Job::Startup(s.list.clone(), s.key.clone(), on)]);
    }
    approve_at(HKEY_CURRENT_USER, &s.list, &s.key, on)
}
pub(crate) fn approve_at(root: HKEY, list: &str, key: &str, on: bool) -> bool {
    let mut v = [0u8; 12];
    v[0] = if on { 2 } else { 3 };
    if !on {
        let t = unsafe { GetSystemTimeAsFileTime() };
        v[4..8].copy_from_slice(&t.dwLowDateTime.to_le_bytes());
        v[8..].copy_from_slice(&t.dwHighDateTime.to_le_bytes());
    }
    reg_set_bytes(root, &format!(r"{APPROVED}\{list}"), key, &v).is_ok()
}

// Rest.

const SCREEN: [GUID; 2] = [GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99), GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e)];
const SLEEP: [GUID; 2] = [GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20), GUID::from_u128(0x29f6c1db_86da_48c5_9fdb_f2b67b1f44da)];

fn scheme<T>(f: impl FnOnce(*const GUID) -> T) -> Option<T> {
    unsafe {
        let mut p = std::ptr::null_mut();
        PowerGetActiveScheme(None, &mut p).ok().ok()?;
        let r = f(p);
        let _ = LocalFree(Some(HLOCAL(p as _)));
        Some(r)
    }
}
fn rest(battery: bool) -> Rest {
    scheme(|s| unsafe {
        let get = |g: &[GUID; 2]| {
            let mut v = 0u32;
            if battery {
                PowerReadDCValueIndex(None, Some(s), Some(&g[0]), Some(&g[1]), &mut v);
            } else {
                let _ = PowerReadACValueIndex(None, Some(s), Some(&g[0]), Some(&g[1]), &mut v);
            }
            v / 60
        };
        Rest { screen: get(&SCREEN), sleep: get(&SLEEP) }
    })
    .unwrap_or_default()
}
fn set_rest(battery: bool, r: Rest) -> bool {
    scheme(|s| unsafe {
        for (g, m) in [(&SCREEN, r.screen), (&SLEEP, r.sleep)] {
            if battery {
                PowerWriteDCValueIndex(None, s, Some(&g[0]), Some(&g[1]), m * 60);
            } else {
                let _ = PowerWriteACValueIndex(None, s, Some(&g[0]), Some(&g[1]), m * 60);
            }
        }
        // It only counts once the plan is chosen again.
        PowerSetActiveScheme(None, Some(s)).is_ok()
    })
    .unwrap_or(false)
}

// Mouse and keyboard.

fn ask<T: Default>(what: SYSTEM_PARAMETERS_INFO_ACTION) -> T {
    let mut v = T::default();
    unsafe {
        let _ = SystemParametersInfoW(what, 0, Some(&mut v as *mut _ as _), Default::default());
    }
    v
}
fn input() -> Input {
    Input {
        speed: ask(SPI_GETMOUSESPEED),
        acceleration: ask::<[i32; 3]>(SPI_GETMOUSE)[2] != 0,
        lines: ask(SPI_GETWHEELSCROLLLINES),
        left_handed: unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0,
        repeat: ask(SPI_GETKEYBOARDSPEED),
        delay: ask(SPI_GETKEYBOARDDELAY),
    }
}
fn set_input(i: &Input) -> bool {
    let was = input();
    let mut ok = true;
    unsafe {
        let mut set = |a, u: u32, p: Option<*mut std::ffi::c_void>| ok &= SystemParametersInfoW(a, u, p, SAVE).is_ok();
        if i.speed != was.speed {
            set(SPI_SETMOUSESPEED, 0, Some(i.speed.clamp(1, 20) as usize as _));
        }
        if i.acceleration != was.acceleration {
            let mut m: [i32; 3] = if i.acceleration { [6, 10, 1] } else { [0; 3] };
            set(SPI_SETMOUSE, 0, Some(m.as_mut_ptr() as _));
        }
        if i.lines != was.lines {
            set(SPI_SETWHEELSCROLLLINES, i.lines, None);
        }
        if i.left_handed != was.left_handed {
            set(SPI_SETMOUSEBUTTONSWAP, i.left_handed as u32, None);
        }
        if i.repeat != was.repeat {
            set(SPI_SETKEYBOARDSPEED, i.repeat.min(31), None);
        }
        if i.delay != was.delay {
            set(SPI_SETKEYBOARDDELAY, i.delay.min(3), None);
        }
    }
    ok
}

// This computer.

fn computer() -> Computer {
    const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
    let get = |p: &str, n: &str| reg_text(HKEY_LOCAL_MACHINE, p, n).map(|s| s.trim().to_string()).unwrap_or_default();
    let build = get(NT, "CurrentBuild");
    // The registry still says 10 on Windows 11.
    let name = if build.parse::<u32>().unwrap_or(0) >= 22000 { get(NT, "ProductName").replace("Windows 10", "Windows 11") } else { get(NT, "ProductName") };
    let (maker, model) = (get(BIOS, "SystemManufacturer"), get(BIOS, "SystemProductName"));
    let mut kb = 0;
    unsafe {
        let _ = GetPhysicallyInstalledSystemMemory(&mut kb);
    }
    let mut graphics: Vec<String> = vec![];
    for i in 0..16 {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(None, i, &mut d, 0) }.as_bool() {
            break;
        }
        let n = text(&d.DeviceString);
        if !n.is_empty() && !graphics.contains(&n) {
            graphics.push(n);
        }
    }
    Computer {
        name: std::env::var("COMPUTERNAME").unwrap_or_default(),
        model: if model.to_lowercase().starts_with(&maker.to_lowercase()) { model } else { format!("{maker} {model}") }.trim().into(),
        processor: get(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString"),
        graphics,
        memory: kb * 1024,
        windows: format!("{name} {}", get(NT, "DisplayVersion")).trim().into(),
        build: format!("{build}.{}", reg_u32(HKEY_LOCAL_MACHINE, NT, "UBR").unwrap_or(0)),
        up: unsafe { GetTickCount64() } / 1000,
    }
}

/// How much is in a folder, without what only looks as if it were in there. `None` when `on` says to stop.
pub fn weigh(dir: &Path, on: &dyn Fn() -> bool) -> Option<u64> {
    use std::os::windows::fs::MetadataExt;
    const ELSEWHERE: u32 = 0x400;
    let (mut sum, mut todo) = (0, vec![dir.to_path_buf()]);
    while let Some(d) = todo.pop() {
        if !on() {
            return None;
        }
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.file_attributes() & ELSEWHERE != 0 {
                continue;
            }
            if m.is_dir() {
                todo.push(e.path());
            } else {
                sum += m.len();
            }
        }
    }
    Some(sum)
}

/// Print Screen alone takes a picture of a part of the screen, as long as nobody has switched that off.
pub fn snips_on_print() -> bool {
    reg_u32(HKEY_CURRENT_USER, r"Control Panel\Keyboard", "PrintScreenKeyForSnippingEnabled") != Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn programs_are_found_in_command_lines() {
        assert_eq!(program(r#""C:\Program Files\App\app.exe" --min"#), r"C:\Program Files\App\app.exe");
        assert_eq!(program(r"C:\Program Files\App\app.exe -x"), r"C:\Program Files\App\app.exe");
        assert_eq!(program("rundll32 shell32.dll"), "rundll32");
        assert_eq!(program(""), "");
    }
    #[test]
    fn scales_count_from_the_recommended_one() {
        let s = |least, now, most| scales(&ScaleOf { least, now, most, ..Default::default() });
        assert_eq!(s(-1, 0, 2), (vec![100, 125, 150, 175], 125, 125));
        assert_eq!(s(0, 0, 3), (vec![100, 125, 150, 175], 100, 100));
        assert_eq!(s(-4, -1, 4).1, 175);
    }
    #[test]
    fn this_computer_can_be_described() {
        let s = look();
        assert!(!s.computer.processor.is_empty() && s.computer.memory > 1 << 30, "{:?}", s.computer);
        assert!((1..=20).contains(&s.input.speed));
        for d in &s.displays {
            assert!(d.sizes.contains(&d.size) && d.rates.contains(&d.hz) && d.scales.contains(&d.scale), "{d:?}");
        }
    }
    #[test]
    fn folders_are_weighed_with_what_is_inside() {
        let d = std::env::temp_dir().join("rancor-weigh");
        std::fs::create_dir_all(d.join("in")).unwrap();
        std::fs::write(d.join("a"), [0; 100]).unwrap();
        std::fs::write(d.join("in/b"), [0; 23]).unwrap();
        assert_eq!(weigh(&d, &|| true), Some(123));
        assert_eq!(weigh(&d, &|| false), None);
        std::fs::remove_dir_all(d).unwrap();
    }
}
