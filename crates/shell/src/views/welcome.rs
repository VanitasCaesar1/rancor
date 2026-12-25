//! The first run: three short questions and nothing else.
use crate::state::*;
use crate::ui::*;
use rancor_core::color::{rgb, Color};
use rancor_core::config::{Edge, Style, Theme};
use rancor_core::i18n::tr;
use rancor_core::{rect, Rect};
use std::rc::Rc;

pub const SIZE: (f32, f32) = (520.0, 512.0);

pub fn draw(ui: &mut Ui, step: u8) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(34.0, 30.0);
    let mut foot = a.cut_bottom(40.0);
    for i in 0..3u8 {
        let on = i == step;
        ui.p.fill(rect(foot.x + i as f32 * 14.0 + if i > step { 14.0 } else { 0.0 }, foot.cy() - 3.5, if on { 21.0 } else { 7.0 }, 7.0), 3.5, if on { c.accent } else { c.track });
    }
    let next = foot.cut_right(140.0);
    match step {
        0 => {
            mark(ui, rect(a.x, a.y, 44.0, 44.0));
            a.cut_top(62.0);
            ui.text(&format!("{} {}", tr("This is"), rancor_core::APP), a.cut_top(36.0), 26.0, 600, c.text);
            a.cut_top(6.0);
            let h = ui.para(tr("It takes the place of the taskbar, with search on the Windows key, and one pill that turns into whatever you need: music, notes, a timer."), a, 14.0, c.dim);
            a.cut_top(h + 20.0);
            for (gl, t) in [
                (g::KEYBOARD, tr("The Windows key opens Start and search")),
                (g::SHIELD, tr("No account, no tracking, everything stays on this PC")),
                (g::RESTART, tr("Quit at any time and your taskbar comes back")),
            ] {
                let mut r = a.cut_top(30.0);
                ui.p.icon(gl, r.cut_left(20.0), 15.0, c.accent);
                r.cut_left(12.0);
                ui.text(t, r, 13.5, 400, c.text);
            }
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(1)));
        }
        1 => {
            head(ui, &mut a, tr("How should it look?"), tr("You can change all of this later in settings."));
            let mac = st.mac();
            let cells = a.cut_top(150.0).columns(2, 14.0);
            for (r, style, name, sub) in [(cells[0], Style::Pill, tr("Pill"), tr("One row of islands around the pill")), (cells[1], Style::Mac, "Mac", tr("A menu bar and a dock"))] {
                screen(ui, r, style, name, sub, mac == (style == Style::Mac));
            }
            a.cut_top(12.0);
            ui.text(tr("Theme"), a.cut_top(26.0), 12.5, 600, c.dim);
            let t = st.cfg.look.theme;
            let set = |t: Theme| Act::Set(Rc::new(move |c| c.look.theme = t));
            ui.segments(
                a.cut_top(42.0),
                &[(tr("Dark").into(), t == Theme::Dark, set(Theme::Dark)), (tr("Light").into(), t == Theme::Light, set(Theme::Light)), (tr("Like Windows").into(), t == Theme::Auto, set(Theme::Auto))],
            );
            a.cut_top(14.0);
            ui.text(tr("Place on the screen"), a.cut_top(26.0), 12.5, 600, c.dim);
            let cell = a.cut_top(42.0);
            if mac {
                let e = st.cfg.bar.side;
                let set = |e: Edge| Act::Set(Rc::new(move |c| c.bar.side = e));
                ui.segments(cell, &[(tr("Left"), Edge::Left), (tr("Bottom"), Edge::Bottom), (tr("Right"), Edge::Right)].map(|(t, x)| (t.into(), e == x, set(x))));
            } else {
                let e = st.cfg.bar.edge;
                let set = |e: Edge| Act::Set(Rc::new(move |c| c.bar.edge = e));
                ui.segments(cell, &[(tr("Bottom"), Edge::Bottom), (tr("Top"), Edge::Top)].map(|(t, x)| (t.into(), e == x, set(x))));
            }
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(0)));
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(2)));
        }
        _ => {
            head(ui, &mut a, tr("How deep should it go?"), tr("Everything here can be undone with one click."));
            let g = &st.cfg.general;
            type Row<'a> = (&'a str, &'a str, bool, Act);
            let rows: [Row; 3] = [
                (tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), g.replace_taskbar, Act::Set(Rc::new(|c| c.general.replace_taskbar ^= true))),
                (tr("Windows key and Alt+Tab"), tr("Open Start and the window switcher from here"), g.win_key && g.alt_tab, {
                    let on = !(g.win_key && g.alt_tab);
                    Act::Set(Rc::new(move |c| (c.general.win_key, c.general.alt_tab) = (on, on)))
                }),
                (tr("Start with Windows"), tr("Be there right after signing in"), st.autostart, Act::Autostart(!st.autostart)),
            ];
            for (t, s, on, act) in rows {
                let r = a.cut_top(60.0).inset(0.0, 4.0);
                ui.card(r);
                let q = r.inset(16.0, 0.0);
                ui.text(t, rect(q.x, q.y + 7.0, q.w - 60.0, 20.0), 13.5, 600, c.text);
                ui.text(s, rect(q.x, q.y + 27.0, q.w - 60.0, 18.0), 12.0, 400, c.dim);
                ui.toggle(q, on, t, act);
            }
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(1)));
            ui.button(next, None, tr("Start"), Kind::Primary, Act::Close);
        }
    }
}
/// A small screen that shows a style, to be chosen by a click.
fn screen(ui: &mut Ui, r: Rect, style: Style, name: &str, sub: &str, on: bool) {
    let c = ui.c;
    ui.card(r);
    let mut a = r.inset(8.0, 8.0);
    let s = a.cut_top(88.0);
    ui.p.fill_gradient(s, 10.0, &[(0.0, rgb(0x3a3f86)), (0.6, rgb(0xb0608f)), (1.0, rgb(0xf0a07a))], false);
    let (glass, ink) = if c.dark { (rgb(0x14151c).alpha(0.82), Color::WHITE.alpha(0.85)) } else { (rgb(0xf4f5fa).alpha(0.86), rgb(0x20222b).alpha(0.8)) };
    let dots = [0x4aa8ff, 0xffc83d, 0xff6b6b, 0x4cd07d, 0xb07bff];
    if style == Style::Mac {
        let bar = rect(s.x, s.y, s.w, 9.0);
        ui.p.clip(bar);
        ui.p.fill(rect(s.x, s.y, s.w, 30.0), 10.0, glass);
        ui.p.unclip();
        for (x, w) in [(8.0, 12.0), (24.0, 9.0), (37.0, 9.0), (s.w - 34.0, 8.0), (s.w - 22.0, 14.0)] {
            ui.p.fill(rect(s.x + x, s.y + 3.5, w, 2.0), 1.0, ink);
        }
        let dock = rect(s.cx() - 41.0, s.bottom() - 21.0, 82.0, 17.0);
        ui.p.fill(dock, 6.0, glass);
        for (i, d) in dots.into_iter().enumerate() {
            ui.p.fill(rect(dock.x + 4.0 + i as f32 * 15.2, dock.y + 2.5, 12.0, 12.0), 3.5, rgb(d));
        }
    } else {
        let y = if ui.st.cfg.bar.edge == Edge::Top { s.y + 5.0 } else { s.bottom() - 17.0 };
        for (x, w) in [(6.0, 34.0), (s.w / 2.0 - 25.0, 50.0), (s.w - 46.0, 40.0)] {
            ui.p.fill(rect(s.x + x, y, w, 12.0), 6.0, glass);
        }
        for (i, d) in dots.into_iter().take(3).enumerate() {
            ui.p.fill(rect(s.x + 11.0 + i as f32 * 9.0, y + 3.0, 6.0, 6.0), 2.0, rgb(d));
        }
        for (x, w) in [(s.w / 2.0 - 16.0, 32.0), (s.w - 38.0, 24.0)] {
            ui.p.fill(rect(s.x + x, y + 5.0, w, 2.0), 1.0, ink);
        }
    }
    a.cut_top(5.0);
    ui.text(name, a.cut_top(20.0).inset(4.0, 0.0), 13.5, 600, c.text);
    ui.text(sub, a.cut_top(18.0).inset(4.0, 0.0), 12.0, 400, c.dim);
    if on {
        ui.p.stroke(r, 18.0, 2.0, c.accent);
    }
    ui.spot(r, name, 18.0, Act::Set(Rc::new(move |c| c.bar.style = style)));
}
fn head(ui: &mut Ui, a: &mut Rect, title: &str, sub: &str) {
    ui.text(title, a.cut_top(36.0), 24.0, 600, ui.c.text);
    ui.text(sub, a.cut_top(24.0), 13.5, 400, ui.c.dim);
    a.cut_top(18.0);
}
pub fn mark(ui: &Ui, r: Rect) {
    crate::ui::mark(ui.p, &ui.c, r);
}
