//! The keys the shell answers instead of Windows. The hook has a thread to itself: whatever the
//! rest of the program does, typing stays immediate.
use crate::Post;
use rancor_core::tiling::Way;
use rancor_core::typing::Typed;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::RwLock;
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    /// The Windows key on its own.
    Win,
    /// Win+1…9, counted from 0; with Shift: a new window.
    App(usize, bool),
    Quick,
    /// What programs had to say.
    Notes,
    Tray,
    /// Win+T: the keyboard goes to the apps on the bar.
    Dock,
    Search,
    /// Win+V: what was copied.
    Clips,
    /// Win+Tab: all windows next to each other.
    Overview,
    /// Win+Shift+S or Print Screen: a picture of the screen.
    Shot,
    /// Alt+Tab pressed; true goes backwards.
    Switch(bool),
    /// Alt released: go to the chosen window.
    SwitchDone,
    /// A key pressed while the switcher is open.
    SwitchKey(u16),
    VolumeUp,
    VolumeDown,
    Mute,
    /// Win and an arrow: the window in front goes there; with Shift to the next screen.
    Tile(Way, bool),
    /// Win and a full stop.
    Emoji,
    /// Ctrl+Shift+Esc.
    Activity,
    /// Caps Lock is on now, or off.
    Caps(bool),
    /// For Alt as on a Mac: the program in front ends, or the next window of it comes.
    Quit,
    Sibling,
    Away,
}

pub static WIN: AtomicBool = AtomicBool::new(false);
pub static ALT_TAB: AtomicBool = AtomicBool::new(false);
pub static OVERVIEW: AtomicBool = AtomicBool::new(false);
pub static VOLUME: AtomicBool = AtomicBool::new(false);
pub static CLIPS: AtomicBool = AtomicBool::new(false);
pub static SHOTS: AtomicBool = AtomicBool::new(false);
pub static TILES: AtomicBool = AtomicBool::new(false);
pub static EMOJI: AtomicBool = AtomicBool::new(false);
pub static ACTIVITY: AtomicBool = AtomicBool::new(false);
/// The left Alt does what the command key does on a Mac.
pub static MAC: AtomicBool = AtomicBool::new(false);
/// Short words and what they turn into. With none nobody looks at what is typed.
static SHORTS: RwLock<Vec<(String, String)>> = RwLock::new(vec![]);
static EXPAND: AtomicBool = AtomicBool::new(false);

pub fn set_shorts(v: Vec<(String, String)>) {
    EXPAND.store(!v.is_empty(), Relaxed);
    *SHORTS.write().unwrap() = v;
}
/// Print Screen alone does it as well.
pub static PRINT: AtomicBool = AtomicBool::new(false);
/// Set by the shell while the window switcher is open.
pub static SWITCHING: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// When keys for a screenshot were pressed last, in milliseconds since the start of Windows; 0 for never.
static SNIP: AtomicU64 = AtomicU64::new(0);

/// Seconds since keys for a screenshot were pressed: Print Screen or Win+Shift+S.
pub fn since_snip() -> Option<u64> {
    let t = SNIP.load(Relaxed);
    (t != 0).then(|| unsafe { GetTickCount64() }.saturating_sub(t) / 1000)
}

/// What to do with one key event. No system calls, so it can be tested.
#[derive(Debug)]
struct Machine {
    win: bool,
    /// Something else was pressed while Win was down, and Windows saw it.
    used: bool,
    /// Something was pressed and we kept it, so Windows thinks Win was pressed alone.
    kept: bool,
    alt: bool,
    shift: bool,
    alt_kept: bool,
    down: [bool; 256],
    /// Keys whose press never got to Windows.
    eaten: [bool; 256],
}
impl Default for Machine {
    fn default() -> Self {
        Self { win: false, used: false, kept: false, alt: false, shift: false, alt_kept: false, down: [false; 256], eaten: [false; 256] }
    }
}
#[derive(Debug, PartialEq, Default)]
struct Verdict {
    swallow: bool,
    /// Slip a meaningless key in, so that releasing Win or Alt does not count as pressing it alone.
    mask: bool,
    key: Option<Key>,
    /// Press this instead.
    instead: Option<Instead>,
}
/// Another key, with those beside it. Shift goes through as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Instead {
    Ctrl(VIRTUAL_KEY),
    Plain(VIRTUAL_KEY),
    /// Everything before the caret in this line goes.
    Line,
}
/// What Alt and a key do on a Mac, with the command key.
fn mac(vk: u16, shift: bool) -> Option<Result<Instead, Key>> {
    use Instead::*;
    Some(match VIRTUAL_KEY(vk) {
        VK_Q => Err(Key::Quit),
        VK_M | VK_H => Err(Key::Away),
        VK_SPACE => Err(Key::Search),
        VK_OEM_3 => Err(Key::Sibling),
        VK_4 | VK_5 if shift => Err(Key::Shot),
        VK_LEFT => Ok(Plain(VK_HOME)),
        VK_RIGHT => Ok(Plain(VK_END)),
        VK_UP => Ok(Ctrl(VK_HOME)),
        VK_DOWN => Ok(Ctrl(VK_END)),
        VK_BACK => Ok(Line),
        v if (0x41..=0x5a).contains(&vk) || (0x30..=0x39).contains(&vk) || matches!(v, VK_OEM_PLUS | VK_OEM_MINUS | VK_OEM_COMMA | VK_RETURN) => Ok(Ctrl(v)),
        _ => return None,
    })
}
struct On {
    win: bool,
    alt_tab: bool,
    overview: bool,
    volume: bool,
    clips: bool,
    shots: bool,
    print: bool,
    tiles: bool,
    emoji: bool,
    activity: bool,
    mac: bool,
    switching: bool,
}

/// The modifiers as Windows sees them.
struct Held {
    win: bool,
    alt: bool,
    shift: bool,
    ctrl: bool,
}

impl Machine {
    /// Some releases never arrive: after Win+L they go to the lock screen, and a program
    /// running as administrator keeps its keys to itself. Without this the letters typed next
    /// would be taken for shortcuts.
    fn agree(&mut self, vk: u16, h: Held) {
        if matches!(VIRTUAL_KEY(vk), VK_LWIN | VK_RWIN | VK_LMENU | VK_RMENU | VK_MENU | VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LCONTROL | VK_RCONTROL) {
            // These change with this very event.
            return;
        }
        self.win &= h.win;
        self.alt &= h.alt;
        self.shift &= h.shift;
        if !h.ctrl {
            self.down[VK_LCONTROL.0 as usize] = false;
            self.down[VK_RCONTROL.0 as usize] = false;
        }
        if !h.win {
            self.down[VK_LWIN.0 as usize] = false;
            self.down[VK_RWIN.0 as usize] = false;
        }
    }
    /// A release has to go where the press went. If Windows saw one and not the other, the key
    /// would stay down for every program.
    fn step(&mut self, vk: u16, down: bool, on: &On) -> Verdict {
        let i = vk as usize & 255;
        let was = std::mem::replace(&mut self.down[i], down);
        let mut out = self.decide(vk, down, was, on);
        if !down {
            out.swallow = std::mem::take(&mut self.eaten[i]);
        } else if !out.swallow {
            self.eaten[i] = false;
        } else if !was {
            self.eaten[i] = true;
        }
        out
    }
    fn decide(&mut self, vk: u16, down: bool, was: bool, on: &On) -> Verdict {
        let v = VIRTUAL_KEY(vk);
        let mut out = Verdict::default();
        match v {
            VK_LWIN | VK_RWIN => {
                if down {
                    if !was {
                        (self.win, self.used, self.kept) = (true, false, false);
                    }
                } else {
                    self.win = false;
                    if !self.used && (on.win || self.kept) {
                        out.mask = true;
                        if !self.kept {
                            out.key = Some(Key::Win);
                        }
                    }
                }
                return out;
            }
            VK_LMENU | VK_RMENU | VK_MENU => {
                if !down {
                    if on.switching {
                        out.key = Some(Key::SwitchDone);
                    }
                    out.mask = std::mem::take(&mut self.alt_kept);
                }
                self.alt = down;
                if self.win {
                    self.used = true;
                }
                return out;
            }
            VK_LSHIFT | VK_RSHIFT | VK_SHIFT => {
                self.shift = down;
                return out;
            }
            VK_LCONTROL | VK_RCONTROL | VK_CONTROL => {
                self.used |= self.win && down;
                return out;
            }
            _ => {}
        }
        if on.volume && !self.win {
            let k = match v {
                VK_VOLUME_UP => Some(Key::VolumeUp),
                VK_VOLUME_DOWN => Some(Key::VolumeDown),
                VK_VOLUME_MUTE => Some(Key::Mute),
                _ => None,
            };
            if let Some(k) = k {
                return Verdict { swallow: true, key: (down && !(was && k == Key::Mute)).then_some(k), ..Default::default() };
            }
        }
        // With another key beside it, it does something else.
        let bare = !self.win && !self.alt && !self.shift && !self.down[VK_LCONTROL.0 as usize] && !self.down[VK_RCONTROL.0 as usize];
        if v == VK_SNAPSHOT && on.print && bare {
            return Verdict { swallow: true, key: (down && !was).then_some(Key::Shot), ..Default::default() };
        }
        if v == VK_TAB && self.alt && !self.win && on.alt_tab {
            self.alt_kept = true;
            return Verdict { swallow: true, key: down.then_some(Key::Switch(self.shift)), ..Default::default() };
        }
        if on.switching && self.alt {
            self.alt_kept = true;
            return Verdict { swallow: true, key: down.then_some(Key::SwitchKey(vk)), ..Default::default() };
        }
        // The right one writes letters in many languages, and comes with Ctrl.
        let ctrl = self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
        if on.activity && vk == VK_ESCAPE.0 && ctrl && self.shift && !self.alt && !self.win {
            return Verdict { swallow: true, key: (down && !was).then_some(Key::Activity), ..Default::default() };
        }
        if on.mac && self.alt && self.down[VK_LMENU.0 as usize] && !self.down[VK_RMENU.0 as usize] && !self.win && !ctrl {
            if let Some(m) = mac(vk, self.shift) {
                self.alt_kept = true;
                return match m {
                    Ok(i) => Verdict { swallow: true, instead: down.then_some(i), ..Default::default() },
                    Err(k) => Verdict { swallow: true, key: (down && !was).then_some(k), ..Default::default() },
                };
            }
        }
        if self.win {
            if !self.alt && !self.down[VK_LCONTROL.0 as usize] && !self.down[VK_RCONTROL.0 as usize] {
                let k = match vk {
                    0x56 if on.clips && !self.shift => Some(Key::Clips),
                    0x53 if on.shots && self.shift => Some(Key::Shot),
                    0x09 if on.overview => Some(Key::Overview),
                    0xbe if on.emoji && !self.shift => Some(Key::Emoji),
                    0xba if on.emoji && !self.shift => Some(Key::Emoji),
                    0x25 if on.tiles => Some(Key::Tile(Way::Left, self.shift)),
                    0x26 if on.tiles => Some(Key::Tile(Way::Up, self.shift)),
                    0x27 if on.tiles => Some(Key::Tile(Way::Right, self.shift)),
                    0x28 if on.tiles => Some(Key::Tile(Way::Down, self.shift)),
                    _ if !on.win => None,
                    0x31..=0x39 => Some(Key::App(vk as usize - 0x31, self.shift)),
                    0x41 if !self.shift => Some(Key::Quick),
                    0x42 if !self.shift => Some(Key::Tray),
                    0x4e if !self.shift => Some(Key::Notes),
                    0x54 if !self.shift => Some(Key::Dock),
                    0x53 | 0x51 if !self.shift => Some(Key::Search),
                    _ => None,
                };
                if let Some(k) = k {
                    self.kept = true;
                    return Verdict { swallow: true, key: (down && !was).then_some(k), ..Default::default() };
                }
            }
            if down {
                self.used = true;
            }
        }
        out
    }
}

thread_local! {
    static STATE: RefCell<(Machine, Option<Post<Key>>)> = RefCell::new((Machine::default(), None));
}

const OURS: usize = 0x534d_4f4f;

const VK_NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
fn mask_key() {
    unsafe {
        SendInput(&[press(VK_NOTHING, false), press(VK_NOTHING, true)], size_of::<INPUT>() as i32);
    }
}

/// Those with a twin among the numbers have to be told apart from it.
fn apart(v: VIRTUAL_KEY) -> bool {
    matches!(v, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_DELETE | VK_INSERT)
}
fn press(v: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: v,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() } | if apart(v) { KEYEVENTF_EXTENDEDKEY } else { Default::default() },
                dwExtraInfo: OURS,
                ..Default::default()
            },
        },
    }
}
/// Press Ctrl+V for the user.
pub fn paste() {
    unsafe {
        SendInput(&[press(VK_CONTROL, false), press(VK_V, false), press(VK_V, true), press(VK_CONTROL, true)], size_of::<INPUT>() as i32);
    }
}
/// Press a key together with others for the user.
pub fn send(with: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
    let down = with.iter().chain([&key]).map(|k| press(*k, false));
    let up = [key].into_iter().chain(with.iter().rev().copied()).map(|k| press(k, true));
    let all: Vec<INPUT> = down.chain(up).collect();
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}
/// Press what is meant instead of the key with Alt, which is let go for that.
fn press_instead(i: Instead) {
    let ctrl = |v| vec![press(VK_CONTROL, false), press(v, false), press(v, true), press(VK_CONTROL, true)];
    let mut all = vec![press(VK_NOTHING, false), press(VK_NOTHING, true), press(VK_LMENU, true)];
    match i {
        // There Ctrl+C ends a program.
        Instead::Ctrl(v) if matches!(v, VK_C | VK_V) && terminal() => {
            all.push(press(VK_SHIFT, false));
            all.extend(ctrl(v));
            all.push(press(VK_SHIFT, true));
        }
        Instead::Ctrl(v) => all.extend(ctrl(v)),
        Instead::Plain(v) => all.extend([press(v, false), press(v, true)]),
        Instead::Line => all.extend([press(VK_SHIFT, false), press(VK_HOME, false), press(VK_HOME, true), press(VK_SHIFT, true), press(VK_BACK, false), press(VK_BACK, true)]),
    }
    all.push(press(VK_LMENU, false));
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}
fn terminal() -> bool {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(GetForegroundWindow(), &mut b) }.max(0) as usize;
    matches!(String::from_utf16_lossy(&b[..n]).as_str(), "ConsoleWindowClass" | "CASCADIA_HOSTING_WINDOW_CLASS" | "mintty" | "VirtualConsoleClass")
}
/// Type this text, whatever the keyboard has on it, after taking `back` letters away.
pub fn write(back: usize, text: &str) {
    let mut all = vec![];
    for _ in 0..back {
        all.extend([press(VK_BACK, false), press(VK_BACK, true)]);
    }
    for u in text.encode_utf16() {
        if u == b'\n' as u16 {
            all.extend([press(VK_RETURN, false), press(VK_RETURN, true)]);
            continue;
        }
        for up in [false, true] {
            let mut i = press(VIRTUAL_KEY(0), up);
            i.Anonymous.ki.wScan = u;
            i.Anonymous.ki.dwFlags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
            all.push(i);
        }
    }
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}
/// The letter this key writes in the window in front. Changes nothing, also not for accents.
fn letter(k: &KBDLLHOOKSTRUCT) -> Option<char> {
    unsafe {
        let mut state = [0u8; 256];
        for v in [VK_SHIFT, VK_CONTROL, VK_MENU] {
            if GetAsyncKeyState(v.0 as i32) < 0 {
                state[v.0 as usize] = 0x80;
            }
        }
        state[VK_CAPITAL.0 as usize] = (GetKeyState(VK_CAPITAL.0 as i32) & 1) as u8;
        let to = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        let mut b = [0u16; 8];
        let n = ToUnicodeEx(k.vkCode, k.scanCode, &state, &mut b, 4, Some(to));
        (n == 1).then(|| char::from_u32(b[0] as u32)).flatten()
    }
}
thread_local! {
    static TYPED: RefCell<(Typed, isize)> = RefCell::new(Default::default());
}
/// `true` when the key ended a short word: then it has been dealt with.
fn expand(k: &KBDLLHOOKSTRUCT) -> bool {
    TYPED.with_borrow_mut(|(t, at)| {
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        if std::mem::replace(at, front) != front {
            t.forget();
        }
        let v = VIRTUAL_KEY(k.vkCode as u16);
        match v {
            VK_BACK => t.back(),
            VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LCONTROL | VK_RCONTROL | VK_LMENU | VK_RMENU | VK_CAPITAL => {}
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_DELETE | VK_ESCAPE | VK_TAB => t.forget(),
            _ => {
                let ctrl = held(VK_CONTROL);
                if held(VK_LWIN) || held(VK_RWIN) || ctrl != held(VK_MENU) {
                    // A shortcut, which may have changed anything. Both together write letters.
                    t.forget();
                } else if let Some(c) = letter(k) {
                    if let Some((back, long)) = t.letter(c, &SHORTS.read().unwrap()) {
                        write(back, &format!("{long}{}", if c == '\r' { '\n' } else { c }));
                        return true;
                    }
                }
            }
        }
        false
    })
}
/// Is this key down just now?
pub fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}
/// Is something held down that would turn Ctrl+V into something else, or Enter, which would repeat?
pub fn busy() -> bool {
    [VK_LWIN, VK_RWIN, VK_SHIFT, VK_CONTROL, VK_MENU, VK_RETURN, VK_V].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != OURS {
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let on = On {
                    win: WIN.load(Relaxed),
                    alt_tab: ALT_TAB.load(Relaxed),
                    overview: OVERVIEW.load(Relaxed),
                    volume: VOLUME.load(Relaxed),
                    clips: CLIPS.load(Relaxed),
                    shots: SHOTS.load(Relaxed),
                    print: PRINT.load(Relaxed),
                    tiles: TILES.load(Relaxed),
                    emoji: EMOJI.load(Relaxed),
                    activity: ACTIVITY.load(Relaxed),
                    mac: MAC.load(Relaxed),
                    switching: SWITCHING.load(Relaxed),
                };
                let v = STATE.with_borrow_mut(|(m, post)| {
                    let held = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
                    let v = VIRTUAL_KEY(k.vkCode as u16);
                    // Held down it comes again and again. The key itself has not arrived yet, so it is still the other way round.
                    if let (true, Some(p)) = (v == VK_CAPITAL && down && !held(v), post.as_ref()) {
                        p(Key::Caps(GetKeyState(VK_CAPITAL.0 as i32) & 1 == 0));
                    }
                    if v == VK_SNAPSHOT || down && v == VK_S && held(VK_SHIFT) && (held(VK_LWIN) || held(VK_RWIN)) {
                        SNIP.store(GetTickCount64(), Relaxed);
                    }
                    m.agree(k.vkCode as u16, Held { win: held(VK_LWIN) || held(VK_RWIN), alt: held(VK_MENU), shift: held(VK_SHIFT), ctrl: held(VK_CONTROL) });
                    if on.switching && !m.alt && !held(VK_MENU) {
                        // Alt was released where we could not see it.
                        SWITCHING.store(false, Relaxed);
                        if let Some(p) = post.as_ref() {
                            p(Key::SwitchDone);
                        }
                    }
                    let v = m.step(k.vkCode as u16, down, &on);
                    if let (Some(key), Some(p)) = (v.key, post.as_ref()) {
                        // Before the shell gets to it, so the next key already goes to the switcher.
                        if matches!(key, Key::Switch(_)) {
                            SWITCHING.store(true, Relaxed);
                        }
                        p(key);
                    }
                    v
                });
                if v.mask {
                    mask_key();
                }
                if let Some(i) = v.instead {
                    press_instead(i);
                }
                if v.swallow || down && EXPAND.load(Relaxed) && expand(k) {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Install the hook. Does nothing if it is already there.
pub fn start(post: Post<Key>) {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("keys", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        STATE.set((Machine::default(), Some(post)));
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        if let Ok(h) = h {
            let _ = UnhookWindowsHookEx(h);
        }
        THREAD.store(0, Relaxed);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
/// Remove the hook entirely, for example while a game runs.
pub fn stop() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if THREAD.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        SWITCHING.store(false, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: On = On { win: true, alt_tab: true, overview: true, volume: true, clips: true, shots: true, print: true, tiles: true, emoji: true, activity: true, mac: false, switching: false };
    fn run(m: &mut Machine, on: &On, keys: &[(u16, bool)]) -> Vec<Verdict> {
        keys.iter().map(|k| m.step(k.0, k.1, on)).collect()
    }
    const LWIN: u16 = VK_LWIN.0;
    const ALT: u16 = VK_LMENU.0;
    const TAB: u16 = VK_TAB.0;

    #[test]
    fn alt_as_on_a_mac() {
        let on = On { mac: true, ..ALL };
        let c = VK_C.0;
        let v = run(&mut Machine::default(), &on, &[(ALT, true), (c, true), (c, false), (ALT, false)]);
        assert_eq!((v[1].instead, v[1].swallow, v[2].swallow), (Some(Instead::Ctrl(VK_C)), true, true));
        assert!(v[3].mask, "or the menu of the program opens");
        let v = run(&mut Machine::default(), &on, &[(ALT, true), (VK_Q.0, true), (VK_Q.0, true)]);
        assert_eq!((v[1].key, v[2].key), (Some(Key::Quit), None));
        // Still the switcher, and the right one still writes letters.
        assert_eq!(run(&mut Machine::default(), &on, &[(ALT, true), (TAB, true)])[1].key, Some(Key::Switch(false)));
        assert!(!run(&mut Machine::default(), &on, &[(VK_LCONTROL.0, true), (VK_RMENU.0, true), (c, true)])[2].swallow);
        assert!(!run(&mut Machine::default(), &ALL, &[(ALT, true), (c, true)])[1].swallow);
    }
    #[test]
    fn arrows_move_windows_unless_ctrl_is_there_too() {
        let left = VK_LEFT.0;
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (left, true), (left, false), (LWIN, false)]);
        assert_eq!((v[1].key, v[1].swallow, v[2].swallow), (Some(Key::Tile(Way::Left, false)), true, true));
        // Not the start menu.
        assert_eq!((v[3].key, v[3].mask), (None, true));
        // Another desktop: that is for Windows.
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (VK_LCONTROL.0, true), (left, true)]);
        assert_eq!((v[2].key, v[2].swallow), (None, false));
        let v = run(&mut Machine::default(), &On { tiles: false, ..ALL }, &[(LWIN, true), (left, true)]);
        assert!(!v[1].swallow);
    }
    #[test]
    fn win_alone_opens_start_and_hides_it_from_windows() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (LWIN, true), (LWIN, false)]);
        assert_eq!(v[2], Verdict { mask: true, key: Some(Key::Win), ..Default::default() });
        assert!(v.iter().all(|v| !v.swallow));
    }
    #[test]
    fn windows_shortcuts_stay_with_windows() {
        // Win+E, Win+Shift+V
        for keys in [&[(LWIN, true), (0x45, true), (0x45, false), (LWIN, false)][..], &[(LWIN, true), (VK_LSHIFT.0, true), (0x56, true), (0x56, false), (VK_LSHIFT.0, false), (LWIN, false)]] {
            assert!(run(&mut Machine::default(), &ALL, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn a_picture_of_the_screen() {
        const P: u16 = VK_SNAPSHOT.0;
        let snip = [(LWIN, true), (VK_LSHIFT.0, true), (0x53, true), (0x53, false), (VK_LSHIFT.0, false), (LWIN, false)];
        let v = run(&mut Machine::default(), &ALL, &snip);
        assert_eq!((v[2].key, v[2].swallow, v[3].swallow, v[5].mask), (Some(Key::Shot), true, true, true));
        // Left to Windows, all of it.
        let v = run(&mut Machine::default(), &On { shots: false, print: false, ..ALL }, &snip);
        assert!(v.iter().all(|v| *v == Verdict::default()));
        let v = run(&mut Machine::default(), &ALL, &[(P, true), (P, true), (P, false)]);
        assert_eq!((v[0].key, v[1].key, v[2].swallow), (Some(Key::Shot), None, true));
        // Alt+Print Screen, Win+Print Screen and Ctrl+Print Screen are something else.
        for with in [ALT, LWIN, VK_LCONTROL.0] {
            assert_eq!(run(&mut Machine::default(), &ALL, &[(with, true), (P, true)])[1], Verdict::default());
        }
    }
    #[test]
    fn numbered_apps() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (0x33, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert_eq!(v[1], Verdict { swallow: true, key: Some(Key::App(2, false)), ..Default::default() });
        assert_eq!(v[2], Verdict { swallow: true, ..Default::default() }, "holding the key does not repeat");
        assert_eq!(v[4], Verdict { mask: true, ..Default::default() }, "start must not open afterwards");
    }
    #[test]
    fn what_was_copied() {
        const V: u16 = 0x56;
        let press = [(LWIN, true), (V, true), (V, true), (V, false), (LWIN, false)];
        // With and without the Windows key itself; neither opens the Start menu of Windows afterwards.
        for on in [ALL, On { win: false, ..ALL }] {
            let v = run(&mut Machine::default(), &on, &press);
            assert_eq!(v[1], Verdict { swallow: true, key: Some(Key::Clips), ..Default::default() });
            assert_eq!((v[2].key, v[2].swallow, v[3].swallow), (None, true, true));
            assert_eq!(v[4], Verdict { mask: true, ..Default::default() });
        }
        // Otherwise the list of Windows opens, and Win+Shift+V is somebody else's.
        for (on, keys) in [(On { clips: false, ..ALL }, &press[..]), (ALL, &[(LWIN, true), (VK_LSHIFT.0, true), (V, true), (V, false)])] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
        // Nothing else is touched when only this is on.
        let v = run(&mut Machine::default(), &On { win: false, ..ALL }, &[(LWIN, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn win_tab() {
        let mut m = Machine::default();
        let v = run(&mut m, &ALL, &[(VK_LWIN.0, true), (VK_TAB.0, true), (VK_TAB.0, true), (VK_TAB.0, false), (VK_LWIN.0, false)]);
        assert_eq!(v[1].key, Some(Key::Overview));
        assert!(v[1].swallow && v[2].swallow && v[2].key.is_none() && v[3].swallow);
        // Letting go of Win afterwards does not open Start, neither ours nor theirs.
        assert!(v[4].mask && v[4].key.is_none());
        let off = On { overview: false, ..ALL };
        assert!(!run(&mut Machine::default(), &off, &[(VK_LWIN.0, true), (VK_TAB.0, true)])[1].swallow);
    }
    #[test]
    fn alt_tab() {
        let mut m = Machine::default();
        let v = run(&mut m, &ALL, &[(ALT, true), (TAB, true)]);
        assert_eq!(v[1].key, Some(Key::Switch(false)));
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(TAB, false), (0x31, true), (ALT, false)]);
        assert_eq!(v[1], Verdict { swallow: true, key: Some(Key::SwitchKey(0x31)), ..Default::default() });
        assert_eq!(v[2], Verdict { mask: true, key: Some(Key::SwitchDone), ..Default::default() });
    }
    #[test]
    fn releases_follow_their_presses() {
        const CTRL: u16 = VK_LCONTROL.0;
        const W: u16 = 0x57;
        let mut m = Machine::default();
        // AltGr is Ctrl and Alt together; W was held before.
        run(&mut m, &ALL, &[(W, true), (CTRL, true), (VK_RMENU.0, true), (TAB, true)]);
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(W, true), (W, false), (CTRL, false), (TAB, false), (0x31, true), (VK_RMENU.0, false)]);
        assert!(v[0].swallow, "repeats belong to the switcher");
        assert!(!v[1].swallow && !v[2].swallow, "Windows saw these go down");
        assert!(v[3].swallow, "and this one it did not");
        assert!(run(&mut m, &ALL, &[(0x31, false)])[0].swallow, "even when the switcher is gone");
        // Win+3, and Win is let go first: what repeats now is typed.
        let v = run(&mut m, &ALL, &[(LWIN, true), (0x33, true), (LWIN, false), (0x33, true), (0x33, false)]);
        assert!(v[1].swallow && !v[3].swallow && !v[4].swallow);
    }
    #[test]
    fn a_release_that_never_came() {
        let mut m = Machine::default();
        // Win+L; Win is let go on the lock screen.
        run(&mut m, &ALL, &[(LWIN, true), (0x4C, true)]);
        m.agree(0x41, Held { win: false, alt: false, shift: false, ctrl: false });
        assert_eq!(m.step(0x41, true, &ALL), Verdict::default(), "just the letter a");
    }
    #[test]
    fn the_activity_monitor_has_its_keys() {
        let (ctrl, esc) = (VK_LCONTROL.0, VK_ESCAPE.0);
        let v = run(&mut Machine::default(), &ALL, &[(ctrl, true), (VK_LSHIFT.0, true), (esc, true), (esc, true), (esc, false)]);
        assert_eq!(v[2].key, Some(Key::Activity));
        assert!(v[2].swallow && v[3].swallow && v[3].key.is_none());
        let v = run(&mut Machine::default(), &ALL, &[(ctrl, true), (esc, true)]);
        assert!(!v[1].swallow, "Ctrl+Esc is something else");
    }
    #[test]
    fn everything_off_changes_nothing() {
        let off =
            On { win: false, alt_tab: false, overview: false, volume: false, clips: false, shots: false, print: false, tiles: false, emoji: false, activity: false, mac: false, switching: false };
        let v = run(&mut Machine::default(), &off, &[(LWIN, true), (0x31, true), (0x56, true), (LWIN, false), (ALT, true), (TAB, true), (ALT, false), (VK_VOLUME_UP.0, true)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
}
