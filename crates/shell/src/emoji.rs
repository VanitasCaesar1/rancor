//! Choosing emoji: the list, the keyboard in it, and typing them where the user was writing.
use crate::app::{App, Tick};
use crate::state::*;
use crate::surface::Place;
use crate::views::{emoji, topic};
use rancor_core::edit::TextBox;
use rancor_core::emoji::{all, find, of, Group};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const RECENT: usize = 27;

impl App {
    pub fn open_emoji(&mut self) {
        self.st.drafts.insert(Field::Emoji, TextBox::default());
        self.emoji_group(Group::Recent);
        self.set_field(Some(Field::Emoji));
    }
    pub fn emoji_group(&mut self, g: Group) {
        self.st.emoji.group = g;
        self.st.drafts.insert(Field::Emoji, TextBox::default());
        self.list_emoji();
    }
    pub fn list_emoji(&mut self) {
        let q = self.st.draft(Field::Emoji).trim().to_string();
        let e = &mut self.st.emoji;
        e.list = if q.is_empty() { of(e.group, &e.recent) } else { find(&q) };
        self.st.selected = 0;
        self.reveal = true;
        self.dirty |= topic::VIEW | topic::EDIT;
    }
    pub fn point_emoji(&mut self) {
        if self.panel() != Some(&What::Emoji) {
            return;
        }
        let Some((h, slot, Some(place @ Place::Body(_)))) = self.hover else { return };
        let Some(Act::Emoji(i)) = self.screens.iter().find(|s| s.input == h).and_then(|s| s.spot(slot, place)).map(|(s, _)| s.act.clone()) else { return };
        if let Some(n) = self.st.emoji.list.iter().position(|x| *x == i).filter(|n| *n != self.st.selected) {
            self.st.selected = n;
            self.dirty |= topic::VIEW;
        }
    }
    /// The keyboard in the list; `false` when the key means nothing there.
    pub fn emoji_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        if self.panel() != Some(&What::Emoji) || self.focus.is_some() || self.shown.menu.is_some() {
            return false;
        }
        let (at, last) = (self.st.selected, self.st.emoji.list.len().saturating_sub(1));
        let row = emoji::COLS;
        let to = match k {
            VK_UP if at >= row => at - row,
            VK_DOWN if at / row < last / row => (at + row).min(last),
            VK_UP | VK_DOWN => at,
            VK_LEFT => at.saturating_sub(1),
            VK_RIGHT => (at + 1).min(last),
            VK_PRIOR => at.saturating_sub(row * emoji::PAGE),
            VK_NEXT => (at + row * emoji::PAGE).min(last),
            VK_TAB if !ctrl => {
                let i = Group::ALL.iter().position(|g| *g == self.st.emoji.group).unwrap_or(0);
                let n = Group::ALL.len();
                let shift = crate::win::held(VK_SHIFT);
                self.emoji_group(Group::ALL[(i + if shift { n - 1 } else { 1 }) % n]);
                return true;
            }
            VK_RETURN => {
                if let Some(i) = self.st.emoji.list.get(at).copied() {
                    self.put_emoji(i);
                }
                return true;
            }
            _ => return false,
        };
        self.st.selected = to;
        self.reveal = true;
        self.dirty |= topic::VIEW;
        true
    }
    /// Type it where the user was, without touching what was copied.
    pub fn put_emoji(&mut self, i: u16) {
        let Some(e) = all().get(i as usize) else { return };
        let r = &mut self.st.emoji.recent;
        r.retain(|s| s != e.sign);
        r.insert(0, e.sign.into());
        r.truncate(RECENT);
        self.unsaved.emoji = true;
        self.later(Tick::Save, 500);
        self.type_there(e.sign.into());
    }
}
