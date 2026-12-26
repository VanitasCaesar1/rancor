//! What each piece of glass shows. Views only read the state; clicking returns an `Act`.
pub mod activity;
pub mod bar;
pub mod centre;
pub mod clips;
pub mod emoji;
pub mod home;
pub mod live;
pub mod mac;
pub mod menu;
pub mod messages;
pub mod quick;
pub mod settings;
pub mod stack;
pub mod start;
pub mod switcher;
pub mod system;
pub mod update;
pub mod welcome;
pub mod widgets;

use crate::state::*;
use crate::ui::{Ctx, Drawn, Sprite, Ui};
use rancor_compose::painter::Shared;
use rancor_core::color::{rgb, Color};
use rancor_core::config::Edge;
use rancor_core::rect;

/// Parts of the state. A view is painted again only when one of its parts changed.
pub mod topic {
    pub const CLOCK: u32 = 1;
    pub const MEDIA: u32 = 1 << 1;
    pub const SOUND: u32 = 1 << 2;
    pub const NET: u32 = 1 << 3;
    pub const POWER: u32 = 1 << 4;
    pub const STATS: u32 = 1 << 5;
    pub const APPS: u32 = 1 << 6;
    pub const ICONS: u32 = 1 << 7;
    pub const NOTES: u32 = 1 << 8;
    pub const TRAY: u32 = 1 << 9;
    pub const WEATHER: u32 = 1 << 10;
    pub const AGENDA: u32 = 1 << 11;
    pub const LISTS: u32 = 1 << 12;
    pub const TIMER: u32 = 1 << 13;
    pub const SEARCH: u32 = 1 << 14;
    pub const LIMITS: u32 = 1 << 15;
    pub const GITHUB: u32 = 1 << 16;
    pub const SCREEN: u32 = 1 << 17;
    pub const WALL: u32 = 1 << 18;
    pub const EDIT: u32 = 1 << 19;
    pub const PRIVACY: u32 = 1 << 20;
    pub const PILL: u32 = 1 << 21;
    pub const VIEW: u32 = 1 << 22;
    pub const UPDATE: u32 = 1 << 23;
    pub const SHELVES: u32 = 1 << 24;
    pub const TITLES: u32 = 1 << 25;
    pub const ALL: u32 = u32::MAX;
}

/// What a surface is called, for those who cannot see it.
pub fn title(st: &State, w: &What) -> String {
    use rancor_core::i18n::tr;
    match w {
        What::Home => tr("Home").into(),
        What::Live => tr("Island").into(),
        What::Centre => tr("Notification Centre").into(),
        What::Start => tr("Start").into(),
        What::Code => tr("Login code").into(),
        What::Clips => tr("Clipboard").into(),
        What::Emoji => tr("Emoji and signs").into(),
        What::Activity => tr("Activity Monitor").into(),
        What::Messages => tr("Messages").into(),
        What::Shot => tr("Screenshot").into(),
        What::Update => tr("New version").into(),
        What::Quick(_) => tr("Quick settings").into(),
        What::Weather => tr("Weather").into(),
        What::Piece(p) => centre::label(*p).1.into(),
        What::Windows(id) => st.app_name(id),
        What::Stack(k, _) => stack::name(st, k),
        What::Carried(w) => st.wins.iter().find(|x| x.hwnd == *w).map_or(String::new(), |x| x.title.clone()),
        What::Settings(_) => tr("Settings").into(),
        What::Welcome(_) => rancor_core::APP.into(),
        What::Switcher => tr("Switch windows").into(),
        What::Menu(Menu::Uninstall(id)) => menu::question(st, id),
        What::Menu(Menu::EmptyBin) => tr("Delete everything in it for good?").into(),
        What::Menu(Menu::Force(exe)) => menu::force(st, exe),
        What::Menu(_) => tr("Menu").into(),
        What::Tip(t) | What::Label(t) => t.clone(),
        What::Island(i) | What::Widget(i) => settings::island_name(*i).into(),
    }
}

pub fn topics(w: &What) -> u32 {
    use rancor_core::config::Island as I;
    use topic::*;
    match w {
        What::Island(I::Pill | I::Second) => PILL | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | SOUND | LISTS | POWER | PRIVACY,
        What::Live => PILL | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | SOUND | LISTS | POWER | VIEW,
        What::Island(I::Status) => CLOCK | NET | SOUND | POWER | WEATHER | PRIVACY,
        What::Island(I::Apps) => APPS | ICONS | NOTES | SHELVES,
        What::Widget(I::Apps) => APPS | ICONS,
        What::Island(I::Menu) => APPS | TITLES,
        What::Island(I::Memory | I::Cpu | I::Disk | I::Network) => STATS,
        What::Widget(I::Memory | I::Cpu | I::Disk | I::Network) => STATS | ICONS,
        What::Island(I::Ai) | What::Widget(I::Ai) => LIMITS | CLOCK,
        What::Island(I::World) => CLOCK | VIEW,
        What::Island(I::Github) | What::Widget(I::Github) => GITHUB,
        What::Island(I::ScreenTime) | What::Widget(I::ScreenTime) => SCREEN | ICONS | VIEW,
        What::Island(I::Wallpaper) | What::Widget(I::Wallpaper) => WALL | ICONS,
        What::Widget(_) => VIEW,
        What::Home => MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | LISTS | EDIT | VIEW | UPDATE,
        What::Centre => MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | LISTS | EDIT | VIEW | WEATHER | POWER | NET | SCREEN,
        What::Start => SEARCH | ICONS | APPS | EDIT | VIEW,
        What::Code => PILL | VIEW,
        What::Clips => LISTS | ICONS | EDIT | VIEW | CLOCK,
        What::Emoji => EDIT | VIEW,
        What::Activity => STATS | ICONS | EDIT | VIEW,
        What::Messages => NOTES | ICONS | EDIT | VIEW | CLOCK,
        What::Shot => PILL | LISTS | ICONS | VIEW,
        What::Update => UPDATE | VIEW,
        What::Switcher => VIEW | ICONS | EDIT,
        What::Quick(_) => SOUND | NET | POWER | TRAY | ICONS | VIEW | EDIT | TIMER,
        What::Weather => WEATHER,
        What::Piece(p) => {
            use rancor_core::config::Piece as P;
            match p {
                P::Music => MEDIA,
                P::Calendar => AGENDA | CLOCK | VIEW,
                P::Weather => WEATHER,
                P::Batteries => POWER | NET,
                P::World => CLOCK,
                P::Screen => SCREEN | CLOCK,
                P::Todo => LISTS | EDIT,
                P::Copied => LISTS | ICONS,
                P::Timer => TIMER,
            }
        }
        What::Windows(_) | What::Carried(_) => APPS | ICONS,
        What::Stack(..) => SHELVES | ICONS | VIEW,
        What::Menu(_) => VIEW,
        What::Tip(_) | What::Label(_) => 0,
        What::Settings(Page::Wallpaper) => VIEW | EDIT | ICONS | WALL,
        What::Settings(Page::Phone) => VIEW | EDIT | ICONS | NET,
        What::Settings(p) if p.of_windows() => VIEW | EDIT | ICONS | NET | SOUND | POWER,
        What::Settings(_) | What::Welcome(_) => VIEW | EDIT | ICONS | UPDATE,
    }
}

/// While this stays the same a change is painted in place; when it differs, the content cross-fades.
pub fn key(st: &State, w: &What) -> String {
    use rancor_core::config::Island as I;
    match w {
        What::Island(I::Pill) if st.island() && !matches!(st.pill(), Pill::Shot | Pill::Toast | Pill::Call) => live::key(st),
        What::Island(I::Second) => format!("second{:?}", st.second()),
        What::Live => format!("live{}", live::room_key(st)),
        What::Island(I::Pill) => match st.pill() {
            Pill::Media => format!("m{}", st.track.as_ref().map_or("", |t| t.title.as_str())),
            Pill::Call => st.phone.call.as_ref().map_or(String::new(), |c| format!("call{}{}", c.uid, c.talking)),
            Pill::Shot => format!("s{}", st.shot.map_or(0, |s| s.id)),
            Pill::Toast => st.toast.as_ref().map_or(String::new(), |t| format!("t{}{}", t.note.id, t.note.title)),
            p => format!("{p:?}"),
        },
        What::Island(i) => format!("{i:?}"),
        What::Home => format!("home{:?}{}", st.tab, st.month),
        What::Centre => format!("centre{}{}", st.month, st.arranging),
        What::Piece(rancor_core::config::Piece::Calendar) => format!("calendar{}", st.month),
        What::Clips => format!("clips{:?}", st.sort),
        What::Emoji => format!("emoji{:?}", st.emoji.group),
        What::Start => format!("start{}", st.draft(Field::Search).is_empty()),
        What::Update => format!("update{:?}", std::mem::discriminant(&st.update.stage)),
        // The list of pages stays, only what is next to it changes.
        What::Settings(_) => "settings".into(),
        w => format!("{w:?}"),
    }
}

/// Size in units of the interface, before scaling.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> (f32, f32) {
    match w {
        What::Island(i) => bar::size(st, sh, ctx, *i),
        What::Home => home::size(st, ctx),
        What::Live => live::size(st),
        What::Centre => centre::size(st, sh, ctx),
        What::Start => start::size(st, ctx),
        What::Code => bar::CODE_SIZE,
        What::Clips => clips::size(ctx),
        What::Emoji => emoji::size(ctx),
        What::Activity => activity::size(ctx),
        What::Messages => messages::size(ctx),
        What::Shot => clips::shot_size(st),
        What::Update => update::size(st, sh, ctx),
        What::Switcher => switcher::size(st, ctx),
        What::Quick(q) => quick::size(st, ctx, *q),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::size(st, ctx, w),
        What::Carried(_) => widgets::PREVIEW,
        What::Piece(p) => centre::piece_size(st, *p),
        What::Stack(k, d) => stack::size(st, ctx, k, d),
        What::Menu(m) => menu::size(st, sh, m),
        What::Label(t) => (sh.measure(t, 13.0, 400, None).0.min(420.0).ceil() + 26.0, 30.0),
        What::Tip(t) => (sh.measure(t, 12.5, 400, None).0.min(420.0).ceil() + 22.0 + if swatch(t).is_some() { 22.0 } else { 0.0 }, 30.0),
        What::Settings(_) => (settings::W.min(ctx.w - 24.0), settings::H.min(ctx.h - 90.0)),
        What::Welcome(n) => welcome::size(ctx, *n),
    }
}

/// From where the scrolled part comes when `b` takes the place of `a`: from below for what is further down the list.
pub fn way(a: &What, b: &What) -> f32 {
    let at = |w: &What| match w {
        What::Settings(p) => Page::ALL.iter().position(|x| x == p),
        _ => None,
    };
    if at(b) < at(a) {
        -16.0
    } else {
        16.0
    }
}
/// Whether one simply takes the place of the other, as colours under a moving pointer do.
pub fn flows(a: &What, b: &What) -> bool {
    matches!((a, b), (What::Settings(_), What::Settings(_))) || matches!((a, b), (What::Tip(_), What::Tip(_)) | (What::Label(_), What::Label(_)))
}
/// A tip that names a colour shows it too.
fn swatch(t: &str) -> Option<rancor_core::color::Color> {
    t.starts_with('#').then(|| rancor_core::color::Color::parse(t)).flatten()
}

/// Corner radius of the glass.
pub fn radius(w: &What, h: f32) -> f32 {
    match w {
        // Goes from edge to edge.
        What::Island(rancor_core::config::Island::Menu) => 0.0,
        What::Island(_) => (h / 2.0).min(24.0),
        What::Menu(_) => 20.0,
        What::Carried(_) => 15.0,
        What::Piece(_) => 18.0,
        What::Tip(_) => 11.0,
        What::Label(_) => 15.0,
        What::Stack(..) => 26.0,
        What::Widget(_) | What::Weather | What::Windows(_) => 28.0,
        // Runs along the round tiles in its corners.
        What::Quick(_) => 42.0,
        _ => 34.0,
    }
}

pub fn draw(ui: &mut Ui, w: &What) {
    match w {
        What::Island(i) => bar::draw(ui, *i),
        What::Home => home::draw(ui),
        What::Live => live::draw(ui),
        What::Centre => centre::draw(ui),
        What::Start => start::draw(ui),
        What::Code => bar::code(ui),
        What::Clips => clips::draw(ui),
        What::Emoji => emoji::draw(ui),
        What::Activity => activity::draw(ui),
        What::Messages => messages::draw(ui),
        What::Shot => clips::shot(ui),
        What::Update => update::draw(ui),
        What::Switcher => switcher::draw(ui),
        What::Quick(q) => quick::draw(ui, *q),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Carried(_) => widgets::draw(ui, w),
        What::Piece(p) => centre::piece(ui, *p),
        What::Menu(m) => menu::draw(ui, m),
        What::Stack(k, d) => stack::draw(ui, k, d),
        What::Label(t) => {
            let a = ui.p.area();
            let to = ui.st.cfg.bar.side;
            let r = match to {
                Edge::Left => rect(-6.0, a.cy() - 8.0, 6.5, 16.0),
                Edge::Right => rect(a.right() - 0.5, a.cy() - 8.0, 6.5, 16.0),
                _ => rect(a.cx() - 8.0, a.bottom() - 0.5, 16.0, 6.5),
            };
            let fill = if ui.c.dark { rgb(0x1d2023).alpha(0.9) } else { rgb(0xf4f4f6).alpha(0.86) };
            ui.out.sprites.push(Sprite { key: "tail:".into(), r, draw: Drawn::Tail(fill, Color::WHITE.alpha(0.16), to), magnify: false });
            ui.center(t, a.inset(6.0, 0.0), 13.0, 400, ui.c.text)
        }
        What::Tip(t) => {
            let mut a = ui.p.area();
            if let Some(c) = swatch(t) {
                a.cut_left(9.0);
                ui.p.fill(a.cut_left(16.0).center(16.0, 16.0), 5.0, c);
            }
            ui.center(t, a.inset(6.0, 0.0), 12.5, 400, ui.c.text)
        }
        What::Settings(p) => settings::draw(ui, *p),
        What::Welcome(n) => welcome::draw(ui, *n),
    }
}

/// The scrolled part, if `draw` declared one. The area is as wide as the window onto it.
pub fn body(ui: &mut Ui, w: &What) {
    match w {
        What::Home => home::body(ui),
        What::Centre => centre::body(ui),
        What::Start => start::body(ui),
        What::Clips => clips::body(ui),
        What::Emoji => emoji::body(ui),
        What::Activity => activity::body(ui),
        What::Messages => messages::body(ui),
        What::Quick(q) => quick::body(ui, *q),
        What::Settings(p) => settings::body(ui, *p),
        What::Update => update::body(ui),
        What::Stack(k, d) => stack::body(ui, k, d),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::body(ui, w),
        _ => {}
    }
}
