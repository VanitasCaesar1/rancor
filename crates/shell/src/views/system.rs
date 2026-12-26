//! The pages of the settings that are about Windows and this computer.
use super::bar::{net_glyph, percent, volume_glyph};
use super::quick::mode_name;
use super::settings::List;
use crate::state::*;
use crate::ui::*;
use rancor_core::color::{rgb, Color};
use rancor_core::config::{Config, Sides};
use rancor_core::date::span;
use rancor_core::i18n::tr;
use rancor_core::rect;
use rancor_platform::defaults::Kind;
use rancor_platform::power::Mode;
use rancor_platform::system::{Display, Do, Input, Rest};
use rancor_platform::tidy::{Junk, To};
use std::rc::Rc;

fn windows(l: &mut List, title: &str, sub: &str, page: &str) {
    l.link(title, sub, Act::Url(format!("ms-settings:{page}")));
}

pub(super) fn rows(l: &mut List, p: Page) {
    match p {
        Page::Wifi => wifi(l),
        Page::Bluetooth => bluetooth(l),
        Page::Sound => sound(l),
        Page::Display => displays(l),
        Page::Wallpaper => wallpaper(l),
        Page::Lock => lock(l),
        Page::Power => power(l),
        Page::Storage => storage(l),
        Page::Startup => startup(l),
        Page::Opens => opens(l),
        Page::Tidy => tidy(l),
        Page::Input => input(l),
        Page::Computer => computer(l),
        _ => {}
    }
}

fn wifi(l: &mut List) {
    let st = l.ui.st;
    let n = &st.net;
    if let Some(on) = n.wifi {
        l.switch("Wi-Fi", if n.name.is_empty() { tr("Not connected") } else { &n.name }, on, Act::Wifi(!on));
    } else {
        l.value(tr("Network"), if n.name.is_empty() { tr("Not connected") } else { &n.name });
    }
    if n.wifi == Some(true) {
        l.section(tr("Networks"));
        if n.blocked {
            l.button(tr("Windows hides the network list"), tr("Allow location access for desktop apps"), tr("Open settings"), Act::Url("ms-settings:privacy-location".into()));
        } else if n.networks.is_empty() {
            l.note(tr("Looking for networks…"));
        }
        for w in &n.networks {
            let sub = match (w.connected, n.failed.as_deref() == Some(&w.ssid)) {
                (true, _) => tr("Connected"),
                (_, true) => tr("Could not connect"),
                _ if w.known => tr("Known"),
                _ if w.secure => tr("Needs a password"),
                _ => tr("Open to everybody"),
            };
            let glyph = g::WIFI[(w.signal as usize / 25).clamp(1, 4)];
            let (label, act) = if w.connected { (tr("Disconnect"), Act::Disconnect) } else { (tr("Connect"), Act::Connect(w.ssid.clone(), w.secure && !w.known)) };
            l.item(glyph, w.connected, &w.ssid, sub, label, act);
            if st.wifi_ask.as_deref() == Some(&w.ssid) {
                l.field(tr("Password"), tr("Enter joins the network"), Field::WifiPassword, tr("Password"));
            }
        }
    }
    l.section(tr("More in Windows"));
    windows(l, tr("Known networks"), "", "network-wifisettings");
    windows(l, "VPN", "", "network-vpn");
    windows(l, tr("Mobile hotspot"), "", "network-mobilehotspot");
    windows(l, tr("Addresses, proxy and adapters"), "", "network-status");
}

fn bluetooth(l: &mut List) {
    let n = &l.ui.st.net;
    let Some(on) = n.bluetooth else {
        l.note(tr("This computer has no Bluetooth."));
        return;
    };
    l.switch("Bluetooth", "", on, Act::Bluetooth(!on));
    if on {
        l.section(tr("Devices"));
        for d in &n.devices {
            let level = d.battery.map(|b| format!(" · {b}%")).unwrap_or_default();
            l.item(g::BLUETOOTH, d.connected, &d.name, &format!("{}{level}", if d.connected { tr("Connected") } else { tr("Paired") }), "", Act::None);
        }
        if n.devices.is_empty() {
            l.note(tr("No paired devices"));
        }
        windows(l, tr("Add a device"), tr("Windows pairs it, here it appears by itself"), "bluetooth");
    }
    let c = &l.ui.st.cfg;
    l.section(tr("Headphones"));
    l.toggle(tr("Show the battery when they connect"), tr("The pill says it for a moment"), c.alerts.headphones, |c| c.alerts.headphones ^= true);
}

fn sound(l: &mut List) {
    let st = l.ui.st;
    let s = &st.sound;
    l.slide(tr("Volume"), &if s.muted { tr("Muted").to_string() } else { percent(s.volume) }, if s.muted { 0.0 } else { s.volume }, Some(volume_glyph(st)), Slide::Volume);
    l.switch(tr("Mute"), "", s.muted, Act::Mute);
    l.section(tr("Play through"));
    for d in &s.devices {
        l.choice(if d.headphones { g::HEADPHONES } else { g::SPEAKER }, &d.name, d.id == s.device, Act::Output(d.id.clone()));
    }
    l.section(tr("Apps"));
    if s.sessions.is_empty() {
        l.note(tr("Nothing is playing"));
    }
    for x in &s.sessions {
        let name = if x.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&x.exe) };
        l.slide(&name, &percent(x.volume), x.volume, None, Slide::App(x.exe.clone()));
    }
    l.section(tr("More in Windows"));
    windows(l, tr("Microphones and formats"), "", "sound");
}

pub fn size_name(s: (u32, u32)) -> String {
    format!("{} × {}", s.0, s.1)
}
fn displays(l: &mut List) {
    let st = l.ui.st;
    if let Some(id) = &st.testing {
        l.item(g::SCREEN, true, tr("Does it look right?"), tr("If nobody answers, it goes back by itself after 15 seconds"), tr("Keep it"), Act::System(Do::Keep(id.clone())));
        l.button(tr("Go back to what it was"), "", tr("Go back"), Act::System(Do::Back(id.clone())));
    }
    for d in &st.sys.displays {
        l.section(&name(d));
        // Which of the brightness controls belongs to it, only Windows' name for the screen tells.
        if let Some(s) = st.screens.iter().find(|s| rancor_platform::util::monitors().iter().any(|m| m.id == s.monitor && m.name == d.id)) {
            l.slide(tr("Brightness"), &percent(s.level), s.level, Some(g::SUN), Slide::Brightness(s.monitor));
        }
        let near = d.scales.iter().filter(|s| **s <= d.best.max(d.scale) + 50).count().min(5);
        let v: Vec<_> = d.scales[..near].iter().map(|s| (format!("{s}%"), *s == d.scale, Act::System(Do::Scale(d.id.clone(), *s)))).collect();
        l.choose(tr("Size of everything"), &tr("Windows recommends {}").replace("{}", &format!("{}%", d.best)), &v);
        let to = |s: (u32, u32), hz: u32| Act::System(Do::Mode(d.id.clone(), s.0, s.1, hz));
        let v: Vec<_> = d.sizes.iter().take(14).map(|s| (size_name(*s), *s == d.size, to(*s, d.hz))).collect();
        l.menu(tr("Resolution"), "", &v);
        if d.rates.len() > 1 {
            let v: Vec<_> = d.rates.iter().map(|r| (format!("{r} Hz"), *r == d.hz, to(d.size, *r))).collect();
            l.menu(tr("Refresh rate"), "", &v);
        } else {
            l.value(tr("Refresh rate"), &format!("{} Hz", d.hz));
        }
    }
    l.section(tr("More in Windows"));
    windows(l, tr("Night light"), tr("Warmer colours in the evening"), "nightlight");
    windows(l, tr("Arrange screens"), "", "display");
    windows(l, "HDR", "", "display-hdr");
}
fn name(d: &Display) -> String {
    match (d.name.is_empty(), d.primary) {
        (false, _) => d.name.clone(),
        (_, true) => tr("Built-in screen").into(),
        _ => tr("Screen").into(),
    }
}

fn wallpaper(l: &mut List) {
    let st = l.ui.st;
    const COLS: usize = 3;
    for row in st.wallpapers.chunks(COLS) {
        let Some(r) = l.block(126.0) else { continue };
        for (p, r) in row.iter().zip(r.columns(COLS, 12.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 12.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => l.ui.p.image(&b, r, 16.0, 1.0),
                None => l.ui.p.fill(r, 16.0, l.ui.c.card),
            }
            l.ui.p.stroke(r, 16.0, 1.0, Color::WHITE.alpha(0.12));
            l.ui.spot(r, &rancor_platform::util::file_stem(p), 16.0, Act::Wallpaper(p.clone()));
        }
    }
    l.section(tr("More in Windows"));
    windows(l, tr("Own pictures, slide shows and themes"), "", "personalization-background");
}

fn lock(l: &mut List) {
    let st = l.ui.st;
    let c = &st.cfg.lock;
    l.toggle(tr("Rancor's lock screen"), tr("When nobody has touched the computer for a while. Then Windows asks for the PIN"), c.on, |c| c.lock.on ^= true);
    if c.on {
        let v: Vec<_> = [1, 2, 3, 5, 10, 15].into_iter().map(|m| (format!("{m} min"), m == c.after, Act::Set(Rc::new(move |c: &mut Config| c.lock.after = m)))).collect();
        l.choose(tr("Comes after"), "", &v);
    }
    l.button(tr("See how it looks"), tr("Move the mouse to come back"), tr("Show"), Act::TryLock);
    let dark = st.sys.rest[st.battery.as_ref().is_some_and(|b| !b.plugged) as usize].screen;
    if c.on && dark > 0 && dark <= c.after as u32 {
        l.note(tr("The screen goes dark first, so nobody will see it. That time is under Battery and power."));
    }
    if c.on {
        l.section(tr("On it"));
        l.toggle(tr("Music"), tr("What plays, with its cover"), c.music, |c| c.lock.music ^= true);
        l.toggle(tr("Calendar"), tr("What comes next. Everybody who passes by can read it"), c.agenda, |c| c.lock.agenda ^= true);
        l.toggle(tr("Weather"), "", c.weather, |c| c.lock.weather ^= true);
    }
    l.section(tr("The one of Windows"));
    l.toggle(tr("The picture of the desktop there too"), tr("Windows Spotlight ends with it; switch it on again in Windows when you want it back"), c.picture, |c| c.lock.picture ^= true);
    windows(l, tr("More in Windows"), "", "lockscreen");
    l.note(tr("Win+L still shows the one of Windows. Only Windows ever asks for the PIN, Rancor does not see it."));
}

fn power(l: &mut List) {
    let st = l.ui.st;
    if let Some(b) = &st.battery {
        let sub = match b.minutes {
            _ if b.charging => tr("Charging").to_string(),
            _ if b.plugged => tr("Plugged in").to_string(),
            Some(m) => format!("{} {}", span(m as i64 * 60), tr("left")),
            None => tr("On battery").to_string(),
        };
        l.meter(tr("Battery"), &sub, &format!("{}%", b.percent), &[(b.percent as f32 / 100.0, if b.percent <= 15 && !b.plugged { l.ui.c.bad } else { l.ui.c.good })]);
    }
    if let Some(m) = st.mode {
        let v: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
        l.choose(tr("Mode"), "", &v);
    }
    if st.plans.len() > 1 {
        l.section(tr("Plan"));
        for p in &st.plans {
            l.choice(g::SPEED, &p.name, p.active, Act::Plan(p.id));
        }
    }
    for (i, r) in st.sys.rest.iter().enumerate() {
        let battery = i == 1;
        if battery && st.battery.is_none() {
            continue;
        }
        l.section(if battery { tr("On battery") } else { tr("Plugged in") });
        let times = |now: u32, make: &dyn Fn(u32) -> Rest| -> Vec<_> {
            [5, 10, 15, 30, 60, 0].into_iter().map(|m| (if m == 0 { tr("Never").to_string() } else { format!("{m} min") }, m == now, Act::System(Do::Rest(battery, make(m))))).collect()
        };
        l.choose(tr("Screen goes dark after"), "", &times(r.screen, &|m| Rest { screen: m, ..*r }));
        l.choose(tr("Sleeps after"), "", &times(r.sleep, &|m| Rest { sleep: m, ..*r }));
    }
    l.section(tr("More in Windows"));
    windows(l, tr("Battery use by app"), "", "batterysaver-usagedetails");
    windows(l, tr("Lid and power button"), "", "powersleep");
}

/// What fills the disk, with a colour for each.
pub fn parts(p: Part) -> (&'static str, Color) {
    match p {
        Part::Apps => (tr("Programs"), rgb(0xff5f57)),
        Part::Data => (tr("Data of programs"), rgb(0xff9f0a)),
        Part::Documents => (tr("Documents and desktop"), rgb(0xffd60a)),
        Part::Downloads => (tr("Downloads"), rgb(0x30d158)),
        Part::Pictures => (tr("Pictures"), rgb(0x64d2ff)),
        Part::Media => (tr("Music and videos"), rgb(0x5e5ce6)),
        Part::Rest => (tr("Windows and everything else"), rgb(0x8e8e93)),
    }
}
fn storage(l: &mut List) {
    let st = l.ui.st;
    let own = std::env::var("SystemDrive").ok().and_then(|d| d.chars().next()).unwrap_or('C');
    for d in &st.drives {
        let used = d.total - d.free;
        let title = if d.label.is_empty() { format!("{}:", d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
        let sub = tr("{} free").replace("{}", &bytes(d.free));
        let v = |n: u64| n as f32 / d.total as f32;
        let known: u64 = st.parts.iter().map(|p| p.1).sum();
        let mine = d.letter == own;
        let mut bar: Vec<_> = st.parts.iter().filter(|_| mine).map(|p| (v(p.1), parts(p.0).1)).collect();
        bar.push((v(used.saturating_sub(if mine { known } else { 0 })), if mine { parts(Part::Rest).1 } else { l.ui.c.accent }));
        l.meter(&title, &sub, &format!("{} / {}", bytes(used), bytes(d.total)), &bar);
        if !mine {
            continue;
        }
        let rest = used.saturating_sub(known);
        for (p, n) in st.parts.iter().copied().chain((!st.weighing).then_some((Part::Rest, rest))) {
            let (name, col) = parts(p);
            l.legend(col, name, &bytes(n), p.folder());
        }
        l.air(8.0);
        if st.weighing {
            l.note(tr("Still adding up…"));
        }
    }
    l.section(tr("Make room"));
    if st.bin_full {
        l.button(tr("Recycle Bin"), "", tr("Empty the Recycle Bin…"), Act::Open(What::Menu(Menu::EmptyBin)));
    }
    windows(l, tr("Clean up"), tr("Temporary files and old updates"), "storagesense");
    windows(l, tr("Uninstall programs"), "", "appsfeatures");
}

fn startup(l: &mut List) {
    let st = l.ui.st;
    l.note(tr("These start when you sign in. The fewer, the sooner the computer is ready."));
    for s in st.sys.startup.iter().filter(|s| !s.shared) {
        l.app(&s.exe, &s.name, if s.on { tr("Starts with Windows") } else { tr("Switched off") }, Some((s.on, Act::System(Do::Startup(s.clone(), !s.on)))));
    }
    let shared: Vec<_> = st.sys.startup.iter().filter(|s| s.shared).collect();
    if !shared.is_empty() {
        l.section(tr("For everybody on this computer"));
        for s in shared {
            l.app(&s.exe, &s.name, if s.on { tr("Starts with Windows") } else { tr("Switched off") }, Some((s.on, Act::System(Do::Startup(s.clone(), !s.on)))));
        }
        l.note(tr("Windows asks for an administrator the first time. After that it stays quiet for a few minutes."));
    }
    l.section(tr("More in Windows"));
    windows(l, tr("Store apps that start by themselves"), "", "startupapps");
}

fn opens(l: &mut List) {
    let st = l.ui.st;
    l.section(tr("Folders"));
    l.toggle(tr("Open folders in Files, everywhere"), tr("From every program, also from Explorer. Explorer has them back when you quit Rancor"), st.cfg.general.folders, |c| c.general.folders ^= true);
    l.section(tr("What opens files now"));
    for (k, app, _) in &st.sys.opens {
        let name = match k {
            Kind::Pictures => tr("Pictures"),
            Kind::Pdf => "PDF",
            Kind::Videos => tr("Videos"),
            Kind::Music => tr("Music"),
            Kind::Text => tr("Text"),
        };
        l.value(name, if app.is_empty() { tr("Nothing yet") } else { app });
    }
    if st.sys.opens.iter().any(|o| !o.2) {
        l.button(tr("Open them with Rancor"), tr("Its preview is there at once and never changes the file"), tr("Choose…"), Act::System(Do::Defaults(tr("A shell for Windows 11"))));
        l.note(tr("Only you can choose this, so the settings of Windows open. Pick Rancor there next to each kind of file."));
    }
    l.section(tr("More in Windows"));
    windows(l, tr("All kinds of files, browser and mail"), "", "defaultapps");
}

fn tidy(l: &mut List) {
    let st = l.ui.st;
    let is = |j: Junk| st.sys.junk.iter().any(|x| x.0 == j && x.1);
    l.note(tr("Windows does all of this by itself. How it was is written down first, so each switch goes back to exactly that."));
    let words = |j: Junk| match j {
        Junk::Start => (tr("Recommendations in Start"), tr("Apps, sites and tips in the Start menu of Windows")),
        Junk::Apps => (tr("Apps nobody asked for"), tr("Windows adds apps it wants to promote")),
        Junk::Tips => (tr("Tips and offers"), tr("“Finish setting up your device” and its friends")),
        Junk::Hints => (tr("Suggestions in Settings and Explorer"), ""),
        Junk::Lock => (tr("Tips on the lock screen"), ""),
        Junk::Ads => (tr("Personal ads"), tr("A number by which programs know you again")),
        Junk::Games => (tr("Recording games"), tr("Ready in the background, also when nobody records")),
        Junk::Web => (tr("Web results in the search of Windows"), ""),
        Junk::News => (tr("The board with news and widgets"), ""),
        Junk::Edge => (tr("Edge in the background"), tr("Starts early and stays when closed. Without it Edge says that it is managed")),
        Junk::Peers => (tr("Updates for other computers"), tr("Yours hands on what it has downloaded")),
        Junk::Recall => ("Recall", tr("Pictures of your screen for the AI of Windows")),
    };
    for admin in [false, true] {
        l.section(if admin { tr("For these Windows asks once") } else { tr("Ads and suggestions") });
        for j in Junk::ALL.into_iter().filter(|j| j.admin() == admin) {
            let (title, sub) = words(j);
            l.switch(title, sub, is(j), Act::System(Do::Tidy(vec![j], if is(j) { To::Off } else { To::On })));
        }
    }
    l.section(tr("All at once"));
    if Junk::ALL.into_iter().any(is) {
        l.button(tr("Switch all of it off"), "", tr("Switch off"), Act::System(Do::Tidy(Junk::ALL.into_iter().filter(|j| is(*j)).collect(), To::Off)));
    }
    if st.sys.tidied {
        l.button(tr("Put everything back"), "", tr("Put back"), Act::System(Do::Tidy(Junk::ALL.to_vec(), To::Back)));
    }
}

fn input(l: &mut List) {
    let i = l.ui.st.sys.input.clone();
    let set = |f: &dyn Fn(&mut Input)| {
        let mut n = i.clone();
        f(&mut n);
        Act::System(Do::Input(n))
    };
    l.section(tr("Mouse and touchpad"));
    l.slide(tr("Pointer speed"), "", (i.speed.max(1) - 1) as f32 / 19.0, None, Slide::Pointer);
    l.switch(tr("Faster when moved fast"), tr("Off is more even, good for games"), i.acceleration, set(&|n| n.acceleration ^= true));
    let v: Vec<_> = [1, 3, 5, 10].into_iter().map(|x| (x.to_string(), x == i.lines, set(&move |n| n.lines = x))).collect();
    l.choose(tr("Lines per step of the wheel"), "", &v);
    let v = [(tr("Left"), false), (tr("Right"), true)].map(|(t, x)| (t.to_string(), x == i.left_handed, set(&move |n| n.left_handed = x)));
    l.choose(tr("Main button"), "", &v);
    l.section(tr("Keyboard"));
    l.slide(tr("Repeat speed"), "", i.repeat as f32 / 31.0, None, Slide::Repeat);
    let v: Vec<_> = [(tr("Short"), 0), (tr("Medium"), 1), (tr("Long"), 2), (tr("Longest"), 3)].into_iter().map(|(t, x)| (t.to_string(), x == i.delay, set(&move |n| n.delay = x))).collect();
    l.choose(tr("Wait before repeating"), "", &v);
    let k = &l.ui.st.cfg.input;
    l.section(tr("Three fingers on the touchpad"));
    l.toggle(tr("Swipe with three fingers"), tr("Up for all windows, down for those of the app, pinch with four for Start"), k.gestures, |c| c.input.gestures ^= true);
    if k.gestures {
        let v = [(tr("Desktops"), Sides::Desktops), (tr("Apps"), Sides::Apps)].map(|(t, x)| (t.to_string(), x == k.sides, Act::Set(std::rc::Rc::new(move |c| c.input.sides = x))));
        l.choose(tr("To the sides"), "", &v);
        l.note(tr("Windows leaves these fingers to Rancor while it runs. If it still answers too, sign out once."));
    }
    l.section(tr("Like on a Mac"));
    l.toggle(tr("Smooth scrolling with the wheel"), tr("In every program; the faster you turn, the further it goes"), k.smooth, |c| c.input.smooth ^= true);
    l.toggle(tr("Alt as the command key"), tr("Alt+C copies, Alt+Q ends a program, Alt+Space searches. The right Alt stays as it is"), k.mac_keys, |c| c.input.mac_keys ^= true);
    l.toggle("Win + .", tr("Our emoji and signs, with a search"), k.emoji, |c| c.input.emoji ^= true);
    l.section(tr("Text shortcuts"));
    for (n, (a, b)) in k.shorts.iter().enumerate() {
        l.button(
            a,
            b,
            tr("Remove"),
            Act::Set(std::rc::Rc::new(move |c| {
                if n < c.input.shorts.len() {
                    c.input.shorts.remove(n);
                }
            })),
        );
    }
    l.field(tr("Add one"), tr("A short word becomes a long text when you type a space after it"), Field::Short, "omw = On my way");
    if !k.shorts.is_empty() {
        l.note(tr("For this the last letters you typed are looked at. They are never written down."));
    }
    l.section(tr("More in Windows"));
    windows(l, tr("Touchpad gestures"), "", "devices-touchpad");
    windows(l, tr("Languages and layouts"), "", "regionlanguage");
}

fn computer(l: &mut List) {
    let st = l.ui.st;
    let c = &st.sys.computer;
    l.section(&c.name);
    for (t, v) in [
        (tr("Model"), &c.model),
        (tr("Processor"), &c.processor),
        (tr("Graphics"), &c.graphics.join(", ")),
        (tr("Memory"), &bytes(c.memory)),
        ("Windows", &c.windows),
        (tr("Build"), &c.build),
        (tr("Running for"), &span(c.up as i64)),
    ] {
        if !v.is_empty() {
            l.value(t, v);
        }
    }
    l.section(tr("What only Windows can do"));
    windows(l, "Windows Update", "", "windowsupdate");
    windows(l, tr("Accounts and sign-in"), "", "yourinfo");
    windows(l, tr("Date, time and region"), "", "dateandtime");
    windows(l, tr("Printers and scanners"), "", "printers");
    windows(l, tr("Permissions of apps"), "", "privacy");
    windows(l, tr("Recovery"), "", "recovery");
    windows(l, tr("Everything else"), "", "");
}

/// The glyph of the network page follows the connection.
pub fn net(st: &State) -> char {
    if st.net.wireless || st.net.wifi.is_some() {
        g::WIFI[4]
    } else {
        net_glyph(st)
    }
}
