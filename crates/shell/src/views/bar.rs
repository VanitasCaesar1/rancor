//! The bar: the islands and the pill at rest.
use crate::state::*;
use crate::ui::*;
use rancor_compose::painter::Shared;
use rancor_compose::Align;
use rancor_core::agents::Phase;
use rancor_core::color::{Color, Palette};
use rancor_core::config::{Ai, Count, Detail, Island};
use rancor_core::date::{countdown, minutes, span, Date};
use rancor_core::feeds::Sky;
use rancor_core::i18n::{plural, tr, weekday_short};
use rancor_core::{rect, Rect};

pub const H: f32 = 30.0;
pub const PILL_H: f32 = 32.0;
pub const SLOT: f32 = 32.0;
const ICON: f32 = 20.0;
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 22.0;
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 6.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out from left to right. Without a painter it only measures.
pub(super) struct Flow<'u, 'a, 'p> {
    pub ui: Option<&'u mut Ui<'a, 'p>>,
    pub sh: &'u Shared,
    pub c: Palette,
    pub x: f32,
    pub h: f32,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    pub fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.x, 0.0, w, self.h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    pub fn gap(&mut self, w: f32) {
        self.x += w;
    }
    pub fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    pub fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    pub fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    if st.mac() && i == Island::Apps {
        return crate::layout::dock(st, ctx).size();
    }
    if st.island() && i == Island::Second {
        return (super::live::REST, super::live::REST);
    }
    let h = if i == Island::Pill && st.island() {
        super::live::height(st)
    } else if i == Island::Pill && (!st.mac() || crate::layout::banner(st)) {
        pill_height(st)
    } else if st.mac() {
        crate::layout::MENU_H
    } else {
        H
    };
    let mut f = Flow { ui: None, sh, c: quiet(st, i), x: 0.0, h };
    island(&mut f, st, ctx, i);
    (f.x.ceil(), h)
}
fn pill_height(st: &State) -> f32 {
    match st.pill() {
        Pill::Toast | Pill::Call => 62.0,
        _ => PILL_H,
    }
}
/// In a menu bar nothing has a colour of its own, unless there is something to worry about.
fn quiet(st: &State, i: Island) -> Palette {
    let pal = st.pal_of(&What::Island(i));
    let accent = if st.mac() && i != Island::Pill { pal.text } else { pal.accent };
    Palette { accent, ..pal }
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, quiet(ui.st, i), ui.p.area().h);
    let sh = ui.p.shared();
    if let Some(whole) = whole(st, i) {
        let mut a = ui.p.area();
        if st.mac() && !crate::layout::banner(st) && !st.island() {
            a = a.inset(0.0, 2.0);
        }
        let s = ui.spot(a, &whole.0, a.h / 2.0, whole.1);
        s.alt = match i {
            Island::Pill if st.island() => Act::Open(What::Menu(Menu::Live(st.going().first().copied()))),
            Island::Second => Act::Open(What::Menu(Menu::Live(st.second()))),
            _ => Act::Open(What::Menu(Menu::Bar)),
        };
        if st.island() && matches!(i, Island::Pill | Island::Second) {
            // It answers by growing.
            s.glow = None;
        }
        if let (Island::Pill, Pill::Flash, Some((Flash::Loaded(p), _))) = (i, st.pill(), &st.flash) {
            s.file = Some(p.clone());
        }
        s.detail = detail(st, i);
        s.take = st.shot.map(|s| s.id).filter(|_| i == Island::Pill && st.pill() == Pill::Shot);
        // Without words on it, it says them when pointed at.
        s.tip = (i == Island::Ai && st.cfg.ai.detail == Detail::Rings).then(|| s.detail.clone());
    }
    island(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h }, st, ctx, i);
}

/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => format!("{}, {}", percent(s.mem_used as f32 / s.mem_total as f32), bytes(s.mem_used)),
        Island::Cpu => percent(s.cpu),
        Island::Disk => s.disks.first().map_or(String::new(), |d| format!("{}: {} {}", d.letter, bytes(d.free), tr("free"))),
        Island::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        Island::World => world(st).map_or(String::new(), |(city, time)| format!("{city} {time}")),
        _ => String::new(),
    }
}

/// The other city and what time it is there.
fn world(st: &State) -> Option<(String, String)> {
    let zone = &st.cfg.feeds.world;
    let there = rancor_platform::zone::local(zone, utc(st))?;
    Some((rancor_platform::zone::city(zone), st.clock(minutes(there))))
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => Some(match st.pill() {
            Pill::Toast => {
                let t = st.toast.as_ref()?;
                (
                    format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
                    match &t.to {
                        To::Sender => Act::NoteOpen(t.note.id),
                        To::Thread(id) => Act::Agent(id.clone()),
                        To::Update => Act::Open(What::Update),
                    },
                )
            }
            Pill::Call => (st.phone.call.as_ref().map(|c| format!("{}: {}", c.app, c.who))?, Act::None),
            Pill::Agents => match st.busy_agents()[..] {
                [a] => (format!("{}: {}", a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
            },
            Pill::Flash if matches!(&st.flash, Some((Flash::Loaded(_), _))) => {
                let Some((Flash::Loaded(p), _)) = &st.flash else { return None };
                (format!("{}: {}", tr("Downloaded"), p.rsplit('\\').next().unwrap_or(p)), Act::Reveal(p.clone()))
            }
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Media => (st.track.as_ref().map(|t| format!("{} – {}", t.title, t.artist))?, Act::Toggle(if st.island() { What::Live } else { What::Home })),
            _ if st.island() => (tr("Island").to_string(), Act::Toggle(What::Live)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::World => Some((tr("World clock").into(), Act::Open(What::Settings(Page::Feeds)))),
        Island::Second => st.second().map(|l| (super::live::name(l).to_string(), Act::Front(l))),
        Island::Status | Island::Apps | Island::Menu => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&rancor_core::usage::Plan, rancor_core::usage::Window)> {
    let seats = rancor_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == rancor_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}/s", bytes(v as u64))
}

/// How full something is, as a short line.
fn meter(f: &mut Flow, v: f32) {
    let c = f.c;
    f.add(26.0, |ui, r| {
        let b = r.center(26.0, 4.0);
        ui.p.fill(b, 2.0, load_track(&c, v));
        ui.p.fill(rect(b.x, b.y, (b.w * v.clamp(0.0, 1.0)).max(4.0), b.h), 2.0, load_color(&c, v));
    });
}
/// A battery one can read without a font.
pub(super) fn battery(ui: &Ui, r: Rect, b: &rancor_platform::power::Battery) {
    let c = ui.c;
    let col = if b.plugged {
        c.good
    } else if b.percent <= 10 {
        c.bad
    } else {
        c.text
    };
    let body = rect(r.x, r.cy() - 5.5, 21.0, 11.0);
    ui.p.fill(body, 3.8, c.text.alpha(0.28));
    ui.p.fill(rect(body.x, body.y, (body.w * b.percent as f32 / 100.0).max(5.0), body.h), 3.8, col);
    ui.p.fill(rect(body.right() + 1.0, r.cy() - 2.0, 1.6, 4.0), 0.8, c.text.alpha(0.4));
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == rancor_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &rancor_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    match i {
        Island::Pill => return pill(f, st),
        Island::Apps if st.mac() => {
            if let Some(ui) = &mut f.ui {
                super::mac::dock(ui);
            }
            return;
        }
        Island::Apps => return apps(f, st, ctx),
        Island::Second => return super::live::second(f, st),
        Island::Menu => return super::mac::menus(f, st, ctx.w),
        Island::Status if st.mac() => return super::mac::status(f, st),
        Island::Status => {
            f.gap(6.0);
            let chunk = |f: &mut Flow, label: &str, detail: String, act: Act, draw: &mut dyn FnMut(&mut Flow)| {
                let from = f.x;
                // The clickable area goes under what is drawn, so reserve it first.
                f.gap(6.0);
                draw(f);
                f.gap(6.0);
                let r = rect(from, 3.0, f.x - from, f.h - 6.0);
                if let Some(ui) = &mut f.ui {
                    let s = ui.spot(r, label, 12.0, act);
                    s.alt = Act::Open(What::Menu(Menu::Bar));
                    s.detail = detail;
                }
            };
            let now = rancor_core::i18n::long_date(day) + ", " + &st.clock(minutes(st.now));
            chunk(f, tr("Home"), now, Act::Toggle(What::Home), &mut |f| {
                f.text(&format!("{} {}", day.d, weekday_short(day.weekday())), 12.0, 400, c.dim);
                f.gap(6.0);
                f.sized(&st.clock(minutes(st.now)), &st.clock(20 * 60), 12.5, 600, c.text);
            });
            if let Some(w) = &st.weather {
                chunk(f, tr("Weather"), degrees(st, w.temp), Act::Toggle(What::Weather), &mut |f| {
                    f.text(sky_glyph(w.sky, w.day), 12.0, 400, c.text);
                    f.gap(4.0);
                    f.text(&degrees(st, w.temp), 12.5, 600, c.text);
                });
            }
            let now = format!("{}, {}", if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name }, percent(st.sound.volume));
            chunk(f, tr("Quick settings"), now, Act::Toggle(What::Quick(Quick::Main)), &mut |f| {
                if !st.in_use.microphone.is_empty() {
                    f.icon(g::MIC, 13.0, c.warn);
                    f.gap(7.0);
                }
                if !st.in_use.camera.is_empty() {
                    f.icon(g::CAMERA, 13.0, c.good);
                    f.gap(7.0);
                }
                f.icon(net_glyph(st), 13.0, if st.net.online { c.text } else { c.dim });
                // The volume shows itself when it changes; here it matters only when there is none, or nothing else to click.
                if st.sound.muted || st.battery.is_none() {
                    f.gap(7.0);
                    f.icon(volume_glyph(st), 13.0, if st.sound.muted { c.dim } else { c.text });
                }
                if let Some(b) = &st.battery {
                    f.gap(7.0);
                    f.sized(&b.percent.to_string(), "88", 12.5, 600, c.text);
                    f.gap(4.0);
                    f.add(24.0, |ui, r| battery(ui, r, b));
                }
            });
            f.gap(6.0);
            return;
        }
        _ => {}
    }
    f.gap(10.0);
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            f.icon(g::MEMORY, 13.0, c.accent);
            f.gap(6.0);
            f.sized(&percent(v), "88%", 12.5, 600, c.text);
            f.gap(5.0);
            f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.0, 400, c.dim);
            f.gap(6.0);
            meter(f, v);
        }
        Island::Cpu => {
            let v = st.stats.cpu;
            f.icon(g::CPU, 13.0, c.accent);
            f.gap(6.0);
            f.sized(&percent(v), "88%", 12.5, 600, c.text);
            f.gap(6.0);
            f.add(30.0, |ui, r| {
                let mut h: Vec<f32> = st.cpu.iter().copied().collect();
                while h.len() < 30 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(rect(r.x, 9.0, r.w, r.h - 18.0), &h[h.len() - 30..], 1.5, load_color(&c, v), true);
            });
        }
        Island::Disk => {
            let d = st.stats.disks.first().cloned().unwrap_or_default();
            let v = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
            f.icon(g::DISK, 13.0, c.accent);
            f.gap(6.0);
            f.text(&bytes(d.free), 12.5, 600, c.text);
            f.gap(5.0);
            f.text(tr("free"), 12.0, 400, c.dim);
            f.gap(6.0);
            meter(f, v);
        }
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)] {
                f.text(&glyph.to_string(), 12.0, 600, c.accent);
                f.gap(3.0);
                f.sized(&speed(v), "88.8 MB/s", 12.0, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if cfg.detail == Detail::Rings && on_bar(st).next().is_some() {
                // One small thing, quiet until a limit is nearly used up. The rest is a click away.
                f.x = (f.h - 20.0) / 2.0;
                f.add(20.0, |ui, r| {
                    for (i, (_, w)) in on_bar(st).take(3).enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 8.6 - 3.1 * i as f32, 1.9, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
                f.x += (f.h - 20.0) / 2.0;
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(16.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 6.6, 2.6, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(6.0);
                if cfg.detail == Detail::Names {
                    f.text(&p.name, 12.0, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), "88%", 12.5, 600, c.text);
            }
            if !any {
                f.icon(g::BOLT, 12.0, c.dim);
                f.gap(6.0);
                f.text(tr("AI limits"), 12.0, 400, c.dim);
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, 13.0, c.text);
            f.gap(6.0);
            f.text(&today.to_string(), 12.5, 600, c.text);
            f.gap(4.0);
            f.text(tr("today"), 12.0, 600, c.text);
            f.gap(7.0);
            for i in (0..7).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(6.0, |ui, r| ui.p.fill(r.center(6.0, 6.0), 1.8, level_color(&c, level)));
                f.gap(if i > 0 { 2.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, 3) {
                f.add(16.0, |ui, r| ui.picture(&IconRef::App(id), r.center(16.0, 16.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 12.5, 600, c.text);
        }
        Island::World => {
            f.icon(g::GLOBE, 13.0, c.accent);
            f.gap(6.0);
            match world(st) {
                Some((city, time)) => f.sized(&format!("{city} {time}"), &format!("{city} {}", st.clock(20 * 60)), 12.5, 600, c.text),
                None => f.text(tr("World clock"), 12.0, 400, c.dim),
            }
        }
        Island::Wallpaper => {
            f.x = 4.0;
            f.add(38.0, |ui, r| {
                let r = r.inset(0.0, 4.0);
                match &st.wallpaper {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.fill(r, r.h / 2.0, c.track),
                }
            });
            f.gap(4.0);
            return;
        }
        _ => {}
    }
    f.gap(12.0);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    rancor_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    f.gap(5.0);
    f.add(SLOT, |ui, r| {
        let a = r.center(28.0, 26.0);
        ui.out.sprites.push(Sprite { key: START.into(), r: a.center(ICON, ICON), draw: Drawn::Mark, magnify: true });
        let s = ui.spot(a, tr("Start"), 9.0, Act::Toggle(What::Start));
        s.alt = Act::Open(What::Menu(Menu::Power));
        s.pic = Some(START.into());
    });
    let n = st.tasks.len().min(ctx.apps);
    for t in &st.tasks[..n] {
        f.add(SLOT, |ui, r| {
            let name = st.app_name(&t.id);
            let on = t.windows.contains(&st.active);
            let alert = st.alert(t);
            let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows", ["okno", "okna", "okien"])) };
            let s = ui.spot(r.center(29.0, 27.0), &format!("{name}{open}"), 9.0, Act::App(t.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            s.tip = Some(name.clone());
            s.drag = Some(t.id.clone());
            s.pic = s.drag.clone();
            let icon = rect(r.cx() - ICON / 2.0, r.cy() - ICON / 2.0 - 1.0, ICON, ICON);
            let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
            let draw = match ui.st.icon(key) {
                Some(b) => Drawn::Icon(b, 1.0),
                None => Drawn::Letter(name),
            };
            ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, magnify: true });
            if !t.windows.is_empty() {
                let w = if on {
                    11.0
                } else if t.windows.len() > 1 {
                    7.0
                } else {
                    3.0
                };
                let col = if alert {
                    c.warn
                } else if on {
                    c.accent
                } else {
                    c.faint
                };
                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(r.cx() - w / 2.0, r.bottom() - 4.0, w, 2.4), draw: Drawn::Dot(col), magnify: false });
            }
        });
    }
    if n < st.tasks.len() {
        f.add(SLOT, |ui, r| {
            let alert = st.tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 14.0, if alert { c.warn } else { c.dim });
            ui.spot(r.center(28.0, 26.0), tr("More apps"), 9.0, Act::Toggle(What::Widget(Island::Apps)));
        });
    }
    f.gap(5.0);
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour).unwrap_or(st.pal.accent)
}

/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    Some(rect(SHOT_GAP, (PILL_H - SHOT_H) / 2.0, w, SHOT_H))
}

fn pill(f: &mut Flow, st: &State) {
    let c = f.c;
    if st.island() && super::live::small(f, st) {
        return;
    }
    match st.pill() {
        // These look the same everywhere.
        Pill::Flash | Pill::Loads => _ = super::live::small(f, st),
        Pill::Idle => {
            f.gap(16.0);
            f.add(7.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.0, c.accent));
            f.gap(8.0);
            f.text(&greeting(st), 12.5, 600, c.text);
            f.gap(18.0);
        }
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(11.0);
            f.add(20.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(20.0, 20.0)),
                None => ui.p.icon(g::CODE, r, 14.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you", ["agent czeka na Ciebie", "agenci czekają na Ciebie", "agentów czeka na Ciebie"]),
                _ => plural(n, "agent at work", "agents at work", ["agent pracuje", "agenci pracują", "agentów pracuje"]),
            };
            let w = f.sh.measure(&title, 12.5, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(60.0, 200.0), |ui, r| ui.text(&title, r, 12.5, 600, if n > 1 && waits { c.warn } else { c.text }));
            if n == 1 {
                f.gap(8.0);
                f.text(doing(a.phase), 12.0, 400, if waits { c.warn } else { c.dim });
            }
            f.gap(16.0);
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            // The colour of the song runs out to the right.
            if let Some(ui) = f.ui.as_mut().filter(|_| !st.mac()) {
                let (a, m) = (ui.p.area(), music_color(st));
                ui.p.fill_gradient(a, a.h / 2.0, &[(0.0, m.alpha(0.34)), (0.6, m.alpha(0.12)), (1.0, m.alpha(0.05))], true);
            }
            f.gap(6.0);
            f.add(22.0, |ui, r| {
                let (r, round) = if st.mac() { (r.center(19.0, 19.0), 5.0) } else { (r.center(22.0, 22.0), 7.0) };
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, round, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(10.0);
            // Always as wide, so that the bar stands still from one song to the next.
            f.add(if st.cfg.home.lyrics { 264.0 } else { 208.0 }, |ui, r| {
                if let Some(l) = st.line() {
                    let w = ui.p.measure(l, 12.5, 600).max(1.0);
                    return ui.words("lyrics", r.center(r.w, 18.0), l, Ui::style((12.5 * r.w / w).clamp(10.0, 12.5), 600, c.text, Align::Left));
                }
                let full = ui.p.measure(&t.title, 12.5, 600).ceil() + 1.0;
                let style = Ui::style(12.5, 600, c.text, Align::Left);
                if full > r.w && st.cfg.look.marquee && st.look.animations {
                    ui.out.marquee = Some((r.center(r.w, 18.0), t.title.clone(), style));
                    return;
                }
                ui.p.text(&t.title, r, style);
                let rest = rect(r.x + full + 7.0, r.y, r.w - full - 7.0, r.h);
                if rest.w > 40.0 {
                    ui.text(&t.artist, rest, 12.0, 400, c.dim);
                }
            });
            f.gap(12.0);
            let playing = t.playing;
            f.add(26.0, |ui, r| {
                if playing {
                    ui.out.wave = Some((r.center(26.0, 14.0), music_color(st)));
                } else {
                    ui.p.icon(g::PLAY, r, 12.0, c.dim);
                }
            });
            f.gap(14.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(10.0);
            f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.0, 2.6, left / t.total.max(1) as f32, c.accent, c.track));
            f.gap(8.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 13.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(24.0, |ui, r| {
                let r = r.center(24.0, 24.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(Toast { note: n, .. }) = &st.toast else { return };
            f.gap(16.0);
            f.add(32.0, |ui, r| match rancor_core::color::Color::parse(&n.body) {
                _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(34.0, 34.0)),
                Some(picked) => ui.p.fill(r.center(30.0, 30.0), 9.0, picked),
                None if n.app == rancor_core::APP => super::welcome::mark(ui, r.center(26.0, 26.0)),
                None => ui.p.icon(g::BELL, r, 20.0, c.dim),
            });
            f.gap(13.0);
            let body = n.body.replace('\n', " · ");
            let w = f.sh.measure(&n.title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(150.0, 330.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(r.x, 11.0, r.w, 20.0), 13.5, 600, c.text);
                ui.text(if body.is_empty() { &n.app } else { &body }, rect(r.x, 31.0, r.w, 18.0), 12.5, 400, c.dim);
            });
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(12.0);
        }
        Pill::Call => super::messages::call(f, st),
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            f.text(tr("Screenshot"), 12.5, 600, c.text);
            f.gap(7.0);
            f.text(tr("Drag it anywhere"), 12.0, 400, c.dim);
            f.gap(18.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 14.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(16.0);
            f.icon(volume_glyph(st), 16.0, c.text);
            f.gap(12.0);
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Phones => {
            let Some((name, level, _)) = &st.phones else { return };
            f.gap(16.0);
            f.icon(g::HEADPHONES, 17.0, c.text);
            f.gap(12.0);
            let w = f.sh.measure(name, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(name, r, 13.0, 600, c.text));
            if let Some(v) = *level {
                let col = if v <= 20 { c.bad } else { c.good };
                f.gap(16.0);
                f.text(&format!("{v}%"), 13.0, 600, col);
                f.gap(8.0);
                f.add(22.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 9.0, 3.0, v as f32 / 100.0, col, c.track));
            } else {
                f.gap(10.0);
                f.text(tr("Connected"), 12.5, 400, c.dim);
            }
            f.gap(14.0);
        }
        Pill::Next(i) => {
            let e = &st.events[i];
            let min = (e.start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&e.title, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&e.title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { format!("{} {min} min", tr("in")) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            f.gap(18.0);
        }
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&format!("{} {}", tr("Code from"), k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
}
