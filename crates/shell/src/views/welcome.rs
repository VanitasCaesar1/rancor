//! The first run: a hello, three choices that are seen at once, and the keys worth knowing. `intro` is what lies behind it.
use crate::state::*;
use crate::ui::*;
use rancor_core::color::{rgb, Color, TINT};
use rancor_core::config::{Edge, Glass, Style, Theme};
use rancor_core::i18n::tr;
use rancor_core::{rect, Rect};
use std::rc::Rc;

/// The last question.
pub const LAST: u8 = 4;

pub fn size(ctx: Ctx, step: u8) -> (f32, f32) {
    let (w, h): (f32, f32) = match step {
        0 => (600.0, 208.0),
        1 => (720.0, 486.0),
        2 => (720.0, 462.0),
        3 => (640.0, 432.0),
        _ => (640.0, 424.0),
    };
    (w.min(ctx.w - 24.0), h.min(ctx.h - 90.0))
}
/// Under the name, which takes the upper part of the screen for itself.
pub fn place(ctx: Ctx, step: u8, s: (f32, f32)) -> Rect {
    let mid = if step == 0 { 0.71 } else { 0.53 };
    let top = (ctx.h * mid - s.1 / 2.0).min(ctx.h - s.1 - 96.0).max(44.0);
    rect(((ctx.w - s.0) / 2.0).round(), top.round(), s.0, s.1)
}

pub fn draw(ui: &mut Ui, step: u8) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(34.0, 28.0);
    let mut foot = a.cut_bottom(44.0);
    if step == 0 {
        ui.text(tr("Tear off the taskbar."), a.cut_top(42.0), 30.0, 700, c.text);
        a.cut_top(4.0);
        ui.para(tr("Music, search, timers, windows and files, all in one piece of glass. Make it yours in four quick steps."), a, 15.0, c.dim);
        ui.button(foot.cut_right(168.0), None, tr("Make it mine"), Kind::Primary, Act::Open(What::Welcome(1)));
        ui.button(foot.cut_right(150.0).inset(6.0, 0.0), None, tr("Skip"), Kind::Quiet, Act::Close);
        ui.text(tr("No account. No tracking."), foot, 13.0, 400, c.dim);
        return;
    }
    // How far along: one mark of a claw for each step.
    for i in 1..=LAST {
        let x = foot.x + 5.0 + (i - 1) as f32 * 14.0;
        ui.p.line((x + 5.0, foot.cy() - 9.0), (x - 3.0, foot.cy() + 9.0), 4.5, if i <= step { c.accent } else { c.track });
    }
    let next = foot.cut_right(168.0);
    let back = foot.cut_right(110.0).inset(6.0, 0.0);
    ui.button(back, None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(step - 1)));
    if step < LAST {
        ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(step + 1)));
    }
    match step {
        1 => {
            head(ui, &mut a, tr("Pick your shape."), tr("Look around while you choose: your screen changes with you."));
            let mac = st.mac();
            let cells = a.cut_top(238.0).columns(2, 16.0);
            for (r, style, name, sub) in [(cells[0], Style::Pill, tr("Pill"), tr("One row of islands around the pill")), (cells[1], Style::Mac, "Mac", tr("A menu bar and a dock"))] {
                shape(ui, r, style, name, sub, mac == (style == Style::Mac));
            }
            a.cut_top(16.0);
            let cell = a.cut_top(42.0);
            if mac {
                let e = st.cfg.bar.side;
                let set = |e: Edge| Act::Set(Rc::new(move |c| c.bar.side = e));
                ui.segments(cell, &[(tr("Dock on the left"), Edge::Left), (tr("Dock at the bottom"), Edge::Bottom), (tr("Dock on the right"), Edge::Right)].map(|(t, x)| (t.into(), e == x, set(x))));
            } else {
                let e = st.cfg.bar.edge;
                let set = |e: Edge| Act::Set(Rc::new(move |c| c.bar.edge = e));
                ui.segments(cell, &[(tr("At the bottom"), Edge::Bottom), (tr("At the top"), Edge::Top)].map(|(t, x)| (t.into(), e == x, set(x))));
            }
        }
        2 => {
            head(ui, &mut a, tr("Pour your glass."), tr("Clear or tinted, it keeps its text readable."));
            let now = st.glass;
            let cells = a.cut_top(146.0).columns(3, 14.0);
            for (r, kind, name) in [(cells[0], Glass::Live, "Liquid Glass"), (cells[1], Glass::Wallpaper, tr("Frosted")), (cells[2], Glass::Solid, tr("Solid"))] {
                pane(ui, r, kind, name, now == kind);
            }
            a.cut_top(16.0);
            let v = (st.cfg.look.tint - TINT.0) / (TINT.1 - TINT.0);
            let mut row = a.cut_top(36.0);
            ui.text(tr("See-through"), row.cut_left(92.0), 14.0, 600, c.text);
            ui.right(tr("Tinted"), row.cut_right(70.0), 14.0, 600, c.text);
            ui.slider(row, v, None, tr("Tint"), Slide::Tint);
            a.cut_top(16.0);
            let t = st.cfg.look.theme;
            let set = |t: Theme| Act::Set(Rc::new(move |c| c.look.theme = t));
            ui.segments(a.cut_top(42.0), &[(tr("Dark"), Theme::Dark), (tr("Light"), Theme::Light), (tr("Like Windows"), Theme::Auto)].map(|(n, x)| (n.into(), t == x, set(x))));
        }
        3 => {
            head(ui, &mut a, tr("Let it take over."), tr("Everything here can be undone with one click."));
            let g = &st.cfg.general;
            type Row<'a> = (&'a str, &'a str, bool, Act);
            let rows: [Row; 3] = [
                (tr("Replace the taskbar"), tr("Quit at any time and your taskbar comes back"), g.replace_taskbar, Act::Set(Rc::new(|c| c.general.replace_taskbar ^= true))),
                (tr("Windows key and Alt+Tab"), tr("Open Start and the window switcher from here"), g.win_key && g.alt_tab, {
                    let on = !(g.win_key && g.alt_tab);
                    Act::Set(Rc::new(move |c| (c.general.win_key, c.general.alt_tab) = (on, on)))
                }),
                (tr("Start with Windows"), tr("Be there right after signing in"), st.autostart, Act::Autostart(!st.autostart)),
            ];
            for (t, s, on, act) in rows {
                let r = a.cut_top(72.0).inset(0.0, 4.0);
                ui.card(r);
                let q = r.inset(20.0, 0.0);
                ui.text(t, rect(q.x, q.y + 11.0, q.w - 60.0, 22.0), 15.0, 600, c.text);
                ui.text(s, rect(q.x, q.y + 33.0, q.w - 60.0, 20.0), 13.0, 400, c.dim);
                ui.toggle(q, on, t, act);
            }
        }
        _ => {
            head(ui, &mut a, tr("Six keys, and it is yours."), tr("The rest finds you. All keys are in the settings."));
            let keys: [(&[&str], &str); 6] = [
                (&["Win"], tr("Search everything")),
                (&["Win", "Tab"], tr("All windows at once")),
                (&["Win", "N"], tr("Notification Centre")),
                (&["Win", "V"], tr("What you copied")),
                (&["Win", "Shift", "S"], tr("Catch the screen and draw on it")),
                (&["Alt", "Tab"], tr("Switch windows")),
            ];
            let two = a.columns(2, 12.0);
            for (i, (caps, what)) in keys.into_iter().enumerate() {
                let col = two[i % 2];
                let r = rect(col.x, col.y + (i / 2) as f32 * 78.0, col.w, 70.0);
                ui.card(r);
                let mut x = r.x + 14.0;
                for k in caps {
                    let w = ui.p.measure(k, 13.0, 700).ceil() + 18.0;
                    let q = rect(x, r.y + 11.0, w.max(26.0), 24.0);
                    ui.p.fill(q, 7.0, c.accent);
                    ui.center(k, q, 13.0, 700, c.on_accent);
                    x += q.w + 5.0;
                }
                ui.text(what, rect(r.x + 14.0, r.y + 39.0, r.w - 24.0, 20.0), 13.5, 400, c.text);
            }
            ui.button(next, None, tr("Let’s go"), Kind::Primary, Act::Close);
        }
    }
}
fn picture(ui: &Ui, s: Rect) {
    match crate::intro::small() {
        Some(b) => ui.p.image(&b, s, 11.0, 1.0),
        None => ui.p.fill_gradient(s, 11.0, &[(0.0, rgb(0xff7a1c)), (0.5, rgb(0xe02a26)), (1.0, rgb(0x3a0818))], false),
    }
}
fn chosen(ui: &Ui, r: Rect) {
    ui.p.stroke(r, 18.0, 2.5, ui.c.accent);
}
/// A small screen that shows a style, to be chosen by a click.
fn shape(ui: &mut Ui, r: Rect, style: Style, name: &str, sub: &str, on: bool) {
    let c = ui.c;
    ui.card(r);
    let mut a = r.inset(9.0, 9.0);
    let s = a.cut_top(170.0);
    picture(ui, s);
    let (glass, ink) = if c.dark { (rgb(0x140a12).alpha(0.8), Color::WHITE.alpha(0.88)) } else { (rgb(0xf8f4f2).alpha(0.86), rgb(0x20222b).alpha(0.8)) };
    let dots = [0x4aa8ff, 0xffc83d, 0xff6b6b, 0x4cd07d, 0xb07bff];
    let pane = |r: Rect, q: f32| {
        ui.p.fill(r, q, glass);
        ui.p.stroke(r, q, 0.8, Color::WHITE.alpha(0.34));
    };
    if style == Style::Mac {
        ui.p.fill(rect(s.x, s.y + 4.0, s.w, 9.0), 0.0, glass);
        ui.p.fill(rect(s.x, s.y, s.w, 13.0), 11.0, glass);
        for (x, w) in [(11.0, 14.0), (30.0, 11.0), (46.0, 11.0), (62.0, 11.0), (s.w - 46.0, 9.0), (s.w - 32.0, 21.0)] {
            ui.p.fill(rect(s.x + x, s.y + 5.0, w, 2.6), 1.3, ink);
        }
        let side = ui.st.cfg.bar.side;
        let long = 118.0;
        let dock = match side {
            Edge::Left => rect(s.x + 5.0, s.cy() - long / 2.0 + 6.0, 25.0, long),
            Edge::Right => rect(s.right() - 30.0, s.cy() - long / 2.0 + 6.0, 25.0, long),
            _ => rect(s.cx() - long / 2.0, s.bottom() - 31.0, long, 25.0),
        };
        pane(dock, 8.0);
        for (i, d) in dots.into_iter().enumerate() {
            let n = 4.5 + i as f32 * 22.6;
            let q = if dock.h > dock.w { rect(dock.x + 4.0, dock.y + n, 17.0, 17.0) } else { rect(dock.x + n, dock.y + 4.0, 17.0, 17.0) };
            ui.p.fill(q, 4.8, rgb(d));
        }
    } else {
        let y = if ui.st.cfg.bar.edge == Edge::Top { s.y + 7.0 } else { s.bottom() - 26.0 };
        for (x, w) in [(9.0, 66.0), (s.w / 2.0 - 42.0, 84.0), (s.w - 79.0, 70.0)] {
            pane(rect(s.x + x, y, w, 19.0), 9.5);
        }
        for (i, d) in dots.into_iter().take(4).enumerate() {
            ui.p.fill(rect(s.x + 15.0 + i as f32 * 14.0, y + 4.5, 10.0, 10.0), 3.0, rgb(d));
        }
        for (x, w) in [(s.w / 2.0 - 27.0, 54.0), (s.w - 68.0, 48.0)] {
            ui.p.fill(rect(s.x + x, y + 8.0, w, 3.0), 1.5, ink);
        }
    }
    a.cut_top(5.0);
    ui.text(name, a.cut_top(22.0).inset(5.0, 0.0), 15.0, 700, c.text);
    ui.text(sub, a.cut_top(18.0).inset(5.0, 0.0), 12.5, 400, c.dim);
    if on {
        chosen(ui, r);
    }
    ui.spot(r, name, 18.0, Act::Set(Rc::new(move |c| c.bar.style = style)));
}
/// A piece of one kind of glass over the picture.
fn pane(ui: &mut Ui, r: Rect, kind: Glass, name: &str, on: bool) {
    let c = ui.c;
    ui.card(r);
    let mut a = r.inset(9.0, 9.0);
    let s = a.cut_top(94.0);
    picture(ui, s);
    let base = if c.dark { rgb(0x140a12) } else { rgb(0xf8f4f2) };
    let q = rect(s.cx() - 52.0, s.cy() - 23.0, 104.0, 46.0);
    ui.p.fill(q.inset(-2.0, -2.0), 17.0, Color::BLACK.alpha(0.2));
    // Frost keeps the colour and loses the picture.
    let warm = rgb(0xb0452c);
    ui.p.fill(
        q,
        15.0,
        match kind {
            Glass::Live | Glass::Auto => base.alpha(0.28),
            Glass::Wallpaper => warm.mix(base, 0.42),
            Glass::Solid => base,
        },
    );
    if kind != Glass::Solid {
        let w = |a: f32| Color::WHITE.alpha(a);
        ui.p.stroke_gradient(q, 15.0, 1.6, &[(0.0, w(0.95)), (0.45, w(0.15)), (1.0, w(0.7))], true);
    }
    let ink = if c.dark { Color::WHITE } else { rgb(0x20222b) };
    ui.p.fill(rect(q.x + 18.0, q.cy() - 6.0, 50.0, 4.0), 2.0, ink.alpha(0.9));
    ui.p.fill(rect(q.x + 18.0, q.cy() + 3.0, 34.0, 4.0), 2.0, ink.alpha(0.55));
    a.cut_top(3.0);
    ui.center(name, a, 14.0, 600, c.text);
    if on {
        chosen(ui, r);
    }
    ui.spot(r, name, 18.0, Act::Set(Rc::new(move |c| c.look.glass = kind)));
}
fn head(ui: &mut Ui, a: &mut Rect, title: &str, sub: &str) {
    ui.text(title, a.cut_top(38.0), 28.0, 700, ui.c.text);
    ui.text(sub, a.cut_top(24.0), 14.5, 400, ui.c.dim);
    a.cut_top(16.0);
}
pub fn mark(ui: &Ui, r: Rect) {
    crate::ui::mark(ui.p, &ui.c, r);
}
