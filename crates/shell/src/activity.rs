//! What runs and what it takes: the list, choosing in it, and ending programs.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use rancor_core::edit::TextBox;
use rancor_core::i18n::tr;
use rancor_core::search::fold;
use rancor_platform::helper::{self, End, Job};
use rancor_platform::procs::Program;
use rancor_platform::{util, wins};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How many rows Page Up and Page Down go.
const PAGE: usize = 8;

fn small(s: &str) -> String {
    s.chars().map(fold).collect()
}

impl App {
    pub fn open_activity(&mut self) {
        self.st.drafts.insert(Field::Activity, TextBox::default());
        self.st.activity.chosen = None;
        self.set_field(Some(Field::Activity));
        self.list_activity();
        self.later(Tick::Stats, 0);
    }
    pub fn activity_came(&mut self, all: Vec<Program>) {
        self.st.activity.all = all;
        self.list_activity();
    }
    pub fn list_activity(&mut self) {
        let q = small(self.st.draft(Field::Activity).trim());
        let st = &self.st;
        let own = std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut v: Vec<Line> = st
            .activity
            .all
            .iter()
            .filter_map(|p| {
                let windows: Vec<_> = st.wins.iter().filter(|w| p.pids.contains(&w.pid)).collect();
                if st.activity.apps && windows.is_empty() {
                    return None;
                }
                let ours = p.exe.to_lowercase() == own;
                let id = windows.first().filter(|_| !ours).and_then(|w| st.owner.get(&w.hwnd));
                let name = if ours { rancor_core::APP.to_string() } else { id.map(|i| st.app_name(i)).unwrap_or_else(|| p.name.clone()) };
                let file = p.exe.rsplit('\\').next().unwrap_or_default();
                if !q.is_empty() && !small(&name).contains(&q) && !small(file).contains(&q) {
                    return None;
                }
                Some(Line {
                    icon: match id {
                        Some(i) => IconRef::App(i.clone()),
                        None if p.exe.contains('\\') => IconRef::App(p.exe.clone()),
                        None => IconRef::Glyph(crate::ui::g::CPU),
                    },
                    name,
                    windows: windows.iter().map(|w| w.hwnd).collect(),
                    stays: p.vital() || ours,
                    p: p.clone(),
                })
            })
            .collect();
        let by = st.activity.by;
        v.sort_by(|a, b| {
            let first = match by {
                By::Name => std::cmp::Ordering::Equal,
                // What is shown as the same is the same, or idle rows would swap places all the time.
                By::Cpu => ((b.p.cpu * 1000.0) as i64).cmp(&((a.p.cpu * 1000.0) as i64)).then(b.p.memory.cmp(&a.p.memory)),
                By::Memory => b.p.memory.cmp(&a.p.memory),
                By::Disk => ((b.p.disk / 1024.0) as i64).cmp(&((a.p.disk / 1024.0) as i64)).then(b.p.memory.cmp(&a.p.memory)),
            };
            first.then_with(|| small(&a.name).cmp(&small(&b.name)))
        });
        self.st.activity.list = v;
        self.dirty |= topic::STATS;
    }
    /// The keyboard in the list; `false` when the key means nothing there.
    pub fn activity_key(&mut self, k: VIRTUAL_KEY) -> bool {
        if self.panel() != Some(&What::Activity) || self.focus.is_some() || self.shown.menu.is_some() {
            return false;
        }
        let list = &self.st.activity.list;
        let last = list.len().saturating_sub(1);
        let at = self.st.activity.chosen.as_ref().and_then(|c| list.iter().position(|l| l.p.exe == *c));
        let to = match k {
            VK_UP => at.map_or(0, |n| n.saturating_sub(1)),
            VK_DOWN => at.map_or(0, |n| (n + 1).min(last)),
            VK_PRIOR => at.map_or(0, |n| n.saturating_sub(PAGE)),
            VK_NEXT => at.map_or(0, |n| (n + PAGE).min(last)),
            _ => return false,
        };
        self.st.activity.chosen = list.get(to).map(|l| l.p.exe.clone());
        self.reveal = true;
        self.dirty |= topic::STATS;
        true
    }
    /// Ask it to close, as if by its own button.
    pub fn quit_program(&mut self, exe: &str) {
        if let Some(l) = self.st.activity.list.iter().find(|l| l.p.exe == exe) {
            l.windows.iter().for_each(|w| wins::close(*w));
            self.after(Tick::Stats, 300);
        }
    }
    /// End it, whatever it is doing.
    pub fn force_quit(&mut self, exe: &str) {
        let Some(l) = self.st.activity.list.iter().find(|l| l.p.exe == exe && !l.stays).cloned() else { return };
        if self.run.hands_off {
            return;
        }
        if l.p.pids.iter().any(|p| wins::is_shell(*p)) {
            return self.act(Act::RestartExplorer, self.keyboard());
        }
        let link = self.link.clone();
        util::thread("force quit", move || {
            let ends: Vec<_> = l.p.pids.iter().map(|p| (*p, helper::end(*p))).collect();
            let more: Vec<_> = ends.iter().filter(|e| e.1 == End::Denied).map(|e| Job::End(e.0)).collect();
            let why = if ends.iter().any(|e| e.1 == End::Vital) {
                Some(tr("Windows cannot run without it"))
            } else if !more.is_empty() && !helper::ask(&more) {
                Some(tr("Windows did not allow it"))
            } else {
                None
            };
            link.send(Msg::Ended(l.name, why));
        });
    }
}
