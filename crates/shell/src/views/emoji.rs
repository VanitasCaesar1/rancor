//! Emoji and signs, under Win+.
use crate::state::*;
use crate::ui::*;
use rancor_compose::EMOJI;
use rancor_core::emoji::{all, Group};
use rancor_core::i18n::tr;
use rancor_core::rect;

const PAD: f32 = 16.0;
pub const COLS: usize = 9;
const CELL: f32 = 44.0;
const LIST: f32 = 6.5 * CELL;
/// How many rows Page Up and Page Down go.
pub const PAGE: usize = 6;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (2.0 * PAD + COLS as f32 * CELL, (PAD + 40.0 + 10.0 + 34.0 + 8.0 + LIST + 10.0 + 34.0 + 12.0).min(ctx.h - 24.0))
}
fn font(g: Group) -> u16 {
    if g == Group::Signs {
        400
    } else {
        EMOJI
    }
}
/// One of each, to stand for all of them.
fn face(g: Group) -> (&'static str, &'static str) {
    match g {
        Group::Recent => ("🕘", tr("Used lately")),
        Group::Faces => ("😀", tr("Faces")),
        Group::People => ("👋", tr("People")),
        Group::Nature => ("🐻", tr("Animals and nature")),
        Group::Food => ("🍔", tr("Food")),
        Group::Fun => ("⚽", tr("Sport and fun")),
        Group::Travel => ("✈️", tr("Travel")),
        Group::Things => ("💡", tr("Things")),
        Group::Symbols => ("❤️", tr("Symbols")),
        Group::Signs => ("€", tr("Signs")),
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, 0.0);
    a.cut_top(PAD);
    a.cut_bottom(12.0);
    ui.field(a.cut_top(40.0), Field::Emoji, tr("Search emoji"), Some(g::SEARCH), 14.0);
    a.cut_top(10.0);
    let tabs = a.cut_top(34.0);
    let looking = !st.draft(Field::Emoji).trim().is_empty();
    for (x, r) in Group::ALL.into_iter().zip(tabs.columns(Group::ALL.len(), 0.0)) {
        let (sign, name) = face(x);
        let (r, on) = (r.center(34.0, 32.0), x == st.emoji.group && !looking);
        if on {
            ui.p.fill(r, 10.0, c.raised);
        }
        let s = ui.spot(r, name, 10.0, Act::EmojiGroup(x));
        s.role = Role::Radio(on);
        s.tip = Some(name.into());
        ui.center(sign, r, 16.0, if x == Group::Signs { 600 } else { EMOJI }, if on { c.text } else { c.dim });
    }
    a.cut_top(8.0);
    let mut foot = a.cut_bottom(34.0);
    a.cut_bottom(10.0);
    if st.emoji.list.is_empty() {
        return ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Emoji));
    }
    if let Some(e) = st.emoji.list.get(st.selected).map(|i| &all()[*i as usize]) {
        ui.center(e.sign, foot.cut_left(40.0), 22.0, font(e.group), c.text);
        foot.cut_left(8.0);
        ui.text(e.name(), foot, 13.0, 600, c.text);
    }
    ui.out.body = Some((a, st.emoji.list.len().div_ceil(COLS) as f32 * CELL));
}
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    for (n, i) in st.emoji.list.iter().enumerate() {
        let r = rect(a.x + (n % COLS) as f32 * CELL, a.y + (n / COLS) as f32 * CELL, CELL, CELL).inset(2.0, 2.0);
        let e = &all()[*i as usize];
        let on = n == st.selected;
        if on {
            ui.out.ring = Some((r, 11.0));
        }
        ui.spot(r, e.name(), 11.0, Act::Emoji(*i)).role = Role::Radio(on);
        if ui.p.sees(r) {
            ui.center(e.sign, r, if e.group == Group::Signs { 20.0 } else { 24.0 }, font(e.group), c.text);
        }
    }
}
