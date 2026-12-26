//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, Slot};
use crate::state::*;
use crate::views::topic;
use rancor_core::config::Island;
use rancor_core::edit::TextBox;
use rancor_core::i18n::tr;
use rancor_core::removal::Remove;
use rancor_core::stash::StashKind;
use rancor_core::store::{OwnEvent, Todo};
use rancor_core::{quickadd, Rect};
use rancor_platform::{apps, audio, clipboard, keys, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        let old = self.shown.menu.as_ref().filter(|_| at.slot == Slot::Menu).map(|m| m.from);
        if let Act::Sub(m) = a {
            return self.fly_out(m, at.monitor, at.slot, at.from);
        }
        if matches!(at.slot, Slot::Menu | Slot::Sub) {
            self.close_menu();
            self.shown.chosen = true;
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    self.close(false);
                }
                if m.hangs() {
                    return self.hang_menu(m, at.monitor, at.from.x);
                }
                self.st.more = keys::held(windows::Win32::UI::Input::KeyboardAndMouse::VK_MENU);
                // One menu takes the place of the other, and one of the dock stands on its icon.
                let (x, y) = match old {
                    Some(r) if matches!(m, Menu::EmptyBin | Menu::Force(_)) => (r.x, r.y),
                    _ if self.st.mac() && at.slot == Slot::Bar(Island::Apps) => self.screen(at.monitor).map_or((at.x, at.y), |s| s.risen(&self.st, at.from)),
                    _ => (at.x, at.y),
                };
                self.open_menu(What::Menu(m), at.monitor, x, y)
            }
            Act::Choose(v) => {
                self.st.choices = v;
                self.open_menu(What::Menu(Menu::Choices), at.monitor, at.from.x, at.from.y);
                if let Some(m) = &mut self.shown.menu {
                    m.from = at.from;
                }
            }
            Act::Leaf(on) => {
                let (v, i) = &mut self.st.trail;
                let to = if on { *i + 1 } else { i.wrapping_sub(1) };
                if let Some(p) = v.get(to).copied() {
                    *i = to;
                    self.open(What::Settings(p), Some(at.monitor), None)
                }
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(What::Stack(k, d)) => {
                // Further down, it stays where it is.
                let from = self.shown.panel.as_ref().filter(|p| matches!(p.what, What::Stack(..))).map_or(at.from, |p| p.from);
                self.open(What::Stack(k, d), Some(at.monitor), Some(from))
            }
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = matches!(w, What::Widget(rancor_core::config::Island::Apps)).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::Stack(path) => {
                let dir = self.st.folder(&path);
                match self.panel() {
                    Some(What::Stack(k, _)) if *k == path => self.close(true),
                    // A file opens by itself.
                    _ if self.st.shelves.get(&dir) == Some(&None) => self.act(Act::Url(dir), at),
                    _ => self.open(What::Stack(path, dir), Some(at.monitor), Some(at.from)),
                }
            }
            Act::StopBackground(id) => {
                let failed = self.st.background.remove(&id).unwrap_or_default().into_iter().filter(|p| !wins::end(*p)).count();
                self.after(Tick::Background, 1500);
                self.dirty |= topic::APPS;
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::Login(id, on) => {
                let (name, target) = (self.st.app_name(&id), self.target(&id));
                if !self.run.hands_off && !rancor_platform::system::set_login(&id, &name, &target, on) {
                    self.say(tr("Windows did not take that"), &name);
                }
            }

            Act::App(id) => self.app(&id),
            Act::Overview(Some(id)) if !self.st.wins.iter().any(|w| !w.minimized && self.st.owner.get(&w.hwnd) == Some(&id)) => self.act(Act::Windows(id), at),
            Act::Overview(only) => self.toggle_mission(only),
            Act::Snap(_) if !self.st.cfg.general.shots => self.act(Act::Url("ms-screenclip:".into()), at),
            Act::Snap(mode) => {
                self.snap_mode_next = mode;
                self.close(false);
                // Our own panel should not be in the picture.
                self.later(Tick::Snap, 350);
            }
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseFilm => jobs::choose_film(&self.link),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::CloseWindow(h) => {
                wins::close(h);
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                self.play_on(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Front(l) => {
                self.st.first = Some(l);
                self.dirty |= topic::PILL | topic::VIEW;
            }
            Act::Room(r) => {
                self.share_look();
                self.st.room = r;
                self.dirty |= topic::VIEW;
            }
            Act::Hush(l) => {
                self.st.hushed.push(l);
                self.close(false);
                self.dirty |= topic::PILL | topic::VIEW;
            }
            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::Emoji(i) => self.put_emoji(i),
            Act::EmojiGroup(g) => self.emoji_group(g),
            Act::Programs(only) => {
                self.st.activity.apps = only;
                self.list_activity();
            }
            Act::Order(by) => {
                self.st.activity.by = by;
                self.list_activity();
            }
            Act::PickProgram(exe) => {
                self.st.activity.chosen = Some(exe);
                self.dirty |= topic::STATS;
            }
            Act::QuitProgram(exe) => self.quit_program(&exe),
            Act::ForceQuit(exe) => self.force_quit(&exe),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = rancor_platform::agents::root().and_then(|r| rancor_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                if let Some(n) = note.as_ref().filter(|n| crate::phone::is(n)) {
                    if self.open_note(n) {
                        return;
                    }
                }
                self.dismiss(id);
                if let Some(n) = note.filter(|n| !n.aumid.is_empty()) {
                    self.app(&self.st.sender(&n));
                    self.close(false);
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesOf(who) => {
                let all: Vec<u32> = self.st.notes.iter().filter(|n| crate::views::centre::sender(n) == who).map(|n| n.id).collect();
                all.into_iter().for_each(|id| self.dismiss(id));
                self.st.spread.remove(&who);
            }
            Act::Spread(who) => {
                if !self.st.spread.remove(&who) {
                    self.st.spread.insert(who);
                }
                self.dirty |= topic::NOTES | topic::VIEW;
            }
            Act::Arranging => {
                self.st.arranging ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::NotesClear => {
                let _ = self.to.notes.send(notify::Cmd::Clear);
                let phone: Vec<u32> = self.st.notes.iter().filter(|n| crate::phone::is(n)).map(|n| n.id).collect();
                phone.into_iter().for_each(|id| self.dismiss(id));
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::Phone(d) => self.dial(d),
            Act::Share(h) => self.hand(h),
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    match h.act {
                        Act::Launch(id) => self.bring(id),
                        act => self.act(act, at),
                    }
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                self.dirty |= topic::NET;
            }
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                power::set_mode(m);
                self.st.mode = power::mode();
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                power::set_plan(id);
                self.st.plans = power::plans();
                self.st.mode = power::mode();
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => {
                self.set(|c| c.desktop.live.clear());
                util::thread("set wallpaper", move || {
                    wallpaper::set(&p);
                });
            }
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Press(keys) => self.press_keys(keys),
            Act::Command(menu, line) => self.command(menu, line),
            Act::Sub(_) => {}
            Act::Arrange(to) => {
                let h = self.st.active;
                self.close(false);
                if !self.run.hands_off && self.st.owner.contains_key(&h) {
                    wins::activate(h);
                    util::thread("arrange", move || wins::arrange(h, to));
                }
            }
            Act::Layout(n) => self.lay_out(n),
            Act::LayoutForget(n) => {
                if n < self.st.layouts.len() {
                    self.st.layouts.remove(n);
                    self.unsaved.layouts = true;
                    self.later(Tick::Save, 500);
                    self.dirty |= topic::VIEW;
                }
            }
            Act::Wear(n, dark) => {
                let d = match n {
                    Some(n) => self.st.cfg.themes.kept.get(n).cloned(),
                    None => Some(rancor_core::config::Dress { dark, ..Default::default() }),
                };
                if let Some(d) = d {
                    self.wear(&d);
                }
            }
            Act::DressForget(n) => self.set(|c| {
                if n < c.themes.kept.len() {
                    let gone = c.themes.kept.remove(n).name;
                    for x in [&mut c.themes.day, &mut c.themes.night] {
                        if *x == gone {
                            x.clear();
                        }
                    }
                }
            }),
            Act::TryLock => {
                self.close(false);
                if let (Ok(e), false) = (std::env::current_exe(), self.run.hands_off) {
                    let _ = std::process::Command::new(e).arg("/s").spawn();
                }
            }
            Act::Hide(id) => {
                self.close(false);
                let all = if id.is_empty() { vec![self.st.active] } else { self.windows_of(&id) };
                all.into_iter().filter(|h| self.st.owner.contains_key(h)).for_each(wins::minimize);
            }
            Act::HideOthers(id) => {
                self.close(false);
                let owner = &self.st.owner;
                self.st.wins.iter().filter(|w| !w.minimized && owner.get(&w.hwnd) != Some(&id)).for_each(|w| wins::minimize(w.hwnd));
            }
            Act::EmptyBin => {
                self.close(false);
                if !self.run.hands_off {
                    let link = self.link.clone();
                    util::thread("empty the bin", move || {
                        util::empty_bin();
                        link.send(jobs::Msg::Bin(util::bin_full()));
                    });
                }
            }
            Act::System(d) => {
                use rancor_platform::system::Do;
                use rancor_platform::tidy::To::{Back, On};
                let menu = self.shown.menu.is_some();
                if menu {
                    self.close_menu();
                }
                if self.run.hands_off {
                    return;
                }
                let sys = &mut self.st.sys;
                // What is certain to work shows at once; Windows takes a moment to confirm it.
                match &d {
                    Do::Mode(id, ..) => {
                        self.st.testing = Some(id.clone());
                        self.after(Tick::Revert, 15_000);
                    }
                    Do::Keep(_) | Do::Back(_) => {
                        self.st.testing = None;
                        self.cancel(Tick::Revert);
                    }
                    Do::Startup(s, on) => sys.startup.iter_mut().filter(|x| *x == s).for_each(|x| x.on = *on),
                    Do::Rest(battery, r) => sys.rest[*battery as usize] = *r,
                    Do::Input(i) => sys.input = i.clone(),
                    Do::Dark(on) => sys.dark_apps = *on,
                    Do::Pointers(n) => sys.pointers.1 = n.clone(),
                    Do::Sounds(n) => sys.sounds.1 = n.clone(),
                    Do::Tidy(all, to) if *to != Back => sys.junk.iter_mut().filter(|j| all.contains(&j.0)).for_each(|j| j.1 = *to == On),
                    _ => {}
                }
                jobs::system(&self.link, Some(d));
                self.dirty |= topic::VIEW;
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                let own = self.st.cfg.general.files;
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    if !own || !crate::files::open(&u) {
                        util::open(&u);
                    }
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                let own = self.st.cfg.general.files;
                util::thread("open", move || {
                    if !own || !crate::files::open_with(&p) {
                        util::reveal(&p);
                    }
                });
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::ClaudeSetup => {
                match crate::install::claude_setup() {
                    Ok(()) => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Err(e) => self.say(tr("That did not work"), &e),
                }
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
    }

    /// What a menu of the menu bar does: go back to the window it is about and press the keys there.
    fn press_keys(&mut self, keys: &str) {
        let (Some(to), Some((with, key))) = (self.back_to_window(), rancor_core::menubar::keys(keys)) else { return };
        let (with, key): (Vec<_>, _) = (with.into_iter().map(VIRTUAL_KEY).collect(), VIRTUAL_KEY(key));
        util::thread("keys", move || {
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(15));
                if wins::root_owner(wins::foreground()) == to && !keys::busy() {
                    // It needs a moment to give the keyboard to the right part of itself.
                    std::thread::sleep(Duration::from_millis(40));
                    return keys::send(&with, key);
                }
            }
        });
    }
    /// Choose a line in a menu that the window itself has.
    fn command(&mut self, menu: isize, line: u32) {
        let Some(to) = self.back_to_window() else { return };
        util::thread("choose", move || {
            // Many ask for something then, and that window belongs in front.
            for _ in 0..30 {
                if wins::root_owner(wins::foreground()) == to {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            rancor_platform::menus::choose(to, menu, line);
        });
    }
    /// The window that the menu bar is about comes forward again, if it may be told something.
    fn back_to_window(&mut self) -> Option<isize> {
        let to = self.st.active;
        self.close(false);
        if self.run.hands_off || !wins::exists(to) || !self.st.owner.contains_key(&to) {
            return None;
        }
        // Windows does not pass anything on to a program that may do more than we may.
        if wins::elevated(wins::pid(util::hwnd(to))) && !wins::elevated(std::process::id()) {
            self.say(tr("Windows did not allow it"), &self.st.front().map_or(String::new(), |id| self.st.app_name(id)));
            return None;
        }
        wins::activate(to);
        Some(to)
    }

    /// A menu of the menu bar. What a program has in it is asked for first, which takes a few milliseconds.
    pub fn hang_menu(&mut self, m: Menu, monitor: isize, x: f32) {
        if let Menu::Real(h, at) = m {
            if self.asked.as_ref().is_some_and(|a| a.0 == m) {
                return;
            }
            self.asked = Some((m, monitor, rancor_core::rect(x, 0.0, 0.0, 0.0)));
            return self.ask_lines(h, at);
        }
        self.asked = None;
        self.open_menu(What::Menu(m), monitor, x, 0.0);
    }
    fn ask_lines(&self, menu: isize, at: u32) {
        let (win, link) = (self.st.active, self.link.clone());
        util::thread("menu", move || link.send(jobs::Msg::Lines(menu, rancor_platform::menus::lines(win, menu, at))));
    }
    pub fn lines(&mut self, menu: isize, v: Vec<Option<rancor_core::menubar::Line>>) {
        // Whoever has gone on to another one does not want this any more.
        let Some((m, monitor, from)) = self.asked.take_if(|a| matches!(a.0, Menu::Real(h, _) | Menu::Further(h, _) if h == menu)) else { return };
        self.st.lines.insert(menu, rancor_core::menubar::tidy(v));
        if m.hangs() {
            self.open_menu(What::Menu(m), monitor, from.x, 0.0);
        } else if self.shown.menu.is_some() {
            self.shown.sub = Some(crate::overlay::Panel { what: What::Menu(m), monitor, from });
            self.dirty |= topic::VIEW;
        }
    }
    /// Another menu, out of a line of the one that is open. `from`: that line.
    pub fn fly_out(&mut self, m: Menu, monitor: isize, slot: Slot, from: Rect) {
        self.cancel(Tick::Fly);
        if self.shown.sub.as_ref().is_some_and(|s| s.what == What::Menu(m.clone())) {
            return;
        }
        // It starts at the edge of the menu, not of the line. A third one takes the place of the second.
        let whole = |s: Slot| self.screen(monitor).and_then(|o| o.surface(s)).map(|s| s.rect);
        let from = match (slot, &self.shown.sub) {
            (Slot::Sub, Some(s)) => s.from,
            _ => whole(Slot::Menu).map_or(from, |w| rancor_core::rect(w.x, from.y, w.w, from.h)),
        };
        if let Menu::Options(id) = &m {
            let target = self.target(id);
            self.st.at_login = rancor_platform::system::at_login(&self.st.app_name(id), &target);
        }
        if let Menu::Further(h, at) = m {
            self.asked = Some((m, monitor, from));
            return self.ask_lines(h, at);
        }
        self.shown.sub = Some(crate::overlay::Panel { what: What::Menu(m), monitor, from });
        self.dirty |= topic::VIEW;
    }

    /// The program of an app.
    fn target(&self, id: &str) -> String {
        self.st.app(id).map(|a| a.target.clone()).filter(|t| !t.is_empty()).unwrap_or(id.into())
    }
    pub fn windows_of(&self, id: &str) -> Vec<isize> {
        self.st.tasks.iter().find(|t| t.id == id).map(|t| t.windows.clone()).unwrap_or_default()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str) {
        // What is on the phone does not open here.
        if id.starts_with(crate::phone::APP) {
            return;
        }
        let w = self.windows_of(id);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                wins::activate(first);
            }
        }
    }
    /// The app as one finds it: its window if there is one, otherwise it starts.
    fn bring(&mut self, id: String) {
        let w = self.windows_of(&id);
        let Some(first) = w.iter().find(|h| **h == self.st.active).or(w.first()).copied() else {
            return self.launch(id, false);
        };
        self.close(false);
        wins::activate(first);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    pub fn dismiss(&mut self, id: u32) {
        if id != 0 {
            if self.st.notes.iter().any(|n| n.id == id && crate::phone::is(n)) {
                self.put_away(id);
            } else {
                let _ = self.to.notes.send(notify::Cmd::Remove(id));
            }
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i), self.screen(at.monitor)) {
            let x = screen.m.x + (at.x * screen.scale).round() as i32;
            let y = screen.m.y + (at.y * screen.scale).round() as i32;
            tray::click(t, c, x, y);
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips | Field::Emoji | Field::Activity | Field::Settings | Field::Talks => {}
            Field::Reply => {
                if let Some(to) = self.st.phone.who.clone().filter(|_| !text.is_empty()) {
                    clear(self);
                    self.send_message(to, text);
                }
            }
            Field::Short => match rancor_core::typing::parse(&text) {
                Some((a, b)) => {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        c.input.shorts.retain(|s| s.0 != a);
                        c.input.shorts.push((a.clone(), b.clone()));
                    });
                }
                None => self.say(tr("Write a short word, an equals sign and the long text"), ""),
            },
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                let Some(e) = quickadd::parse(&text, today) else { return };
                // On another day's page a day has to be named only to mean a different one.
                let day = if f == Field::Agenda && e.day == today { self.st.day } else { e.day };
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Layout => {
                let name = text.trim().to_string();
                if !name.is_empty() {
                    clear(self);
                    self.set_field(None);
                    self.keep_layout(name);
                }
            }
            Field::Dress => {
                let name = text.trim().to_string();
                if !name.is_empty() {
                    clear(self);
                    self.set_field(None);
                    self.keep_dress(name);
                }
            }
            Field::World => {
                let city = self.st.draft(Field::World).trim().to_string();
                match rancor_platform::zone::find(&city) {
                    Some(zone) => {
                        self.set_field(None);
                        self.st.drafts.remove(&Field::World);
                        self.set(|c| {
                            c.feeds.world = zone;
                            if !c.bar.order.contains(&Island::World) {
                                c.bar.order.push(Island::World);
                            }
                        });
                    }
                    None if city.is_empty() => {}
                    None => self.say(tr("No time zone with that name"), &city),
                }
            }
            Field::Name | Field::Font | Field::Github => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(rancor_core::color::Color, i32, i32, bool)>) {
        self.shown.tip = None;
        self.dirty |= topic::VIEW;
        let Some((c, _, _, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
