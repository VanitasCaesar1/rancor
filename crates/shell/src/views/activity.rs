//! What runs on the computer and what it takes, in the middle of the screen.
use super::bar::{load_color, percent, speed};
use super::widgets::share;
use crate::state::*;
use crate::ui::*;
use rancor_core::i18n::tr;
use rancor_core::rect;
use rancor_core::Rect;

const PAD: f32 = 18.0;
const ROW: f32 = 38.0;
/// The columns with numbers.
const COL: f32 = 104.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (780.0_f32.min(ctx.w - 24.0), 640.0_f32.min(ctx.h - 90.0))
}
/// The one that can be ended.
fn chosen(st: &State) -> Option<&Line> {
    let c = st.activity.chosen.as_ref()?;
    st.activity.list.iter().find(|l| l.p.exe == *c)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, 0.0);
    a.cut_top(14.0);
    let mut head = a.cut_top(36.0);
    ui.icon_button(head.cut_right(32.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(8.0);
    ui.field(head.cut_right(190.0).center(190.0, 32.0), Field::Activity, tr("Search"), Some(g::SEARCH), 13.0);
    head.cut_right(12.0);
    let both = [(tr("Apps").to_string(), st.activity.apps, Act::Programs(true)), (tr("Everything").to_string(), !st.activity.apps, Act::Programs(false))];
    ui.segments(head.cut_right(200.0).center(200.0, 32.0), &both);
    ui.text(tr("Activity Monitor"), head, 17.0, 600, c.text);
    a.cut_top(10.0);

    // The order is chosen in the heads of the columns.
    let mut heads = a.cut_top(26.0).inset(12.0, 0.0);
    for (by, name) in [(By::Disk, tr("Read and written")), (By::Memory, tr("Memory")), (By::Cpu, tr("Processor"))] {
        column(ui, heads.cut_right(COL), by, name, true);
    }
    column(ui, heads, By::Name, tr("Name"), false);
    ui.p.fill(rect(a.x, a.y - 0.5, a.w, 1.0), 0.0, c.line);

    a.cut_bottom(14.0);
    let mut foot = a.cut_bottom(34.0);
    let pick = chosen(st);
    let (can_quit, can_end) = (pick.is_some_and(|l| !l.windows.is_empty() && !l.stays), pick.is_some_and(|l| !l.stays));
    let exe = pick.map(|l| l.p.exe.clone()).unwrap_or_default();
    for (label, on, act) in [(tr("Force quit"), can_end, Act::Open(What::Menu(Menu::Force(exe.clone())))), (tr("Quit"), can_quit, Act::QuitProgram(exe))] {
        let w = ui.p.measure(label, 13.0, 600) + 34.0;
        let r = foot.cut_right(w);
        foot.cut_right(8.0);
        if on {
            ui.button(r, None, label, Kind::Normal, act);
        } else {
            ui.pane(r, r.h / 2.0, c.card);
            ui.center(label, r, 13.0, 600, c.faint);
        }
    }
    let n: usize = st.activity.all.iter().map(|p| p.pids.len()).sum();
    let say = match pick {
        Some(l) if l.p.pids.len() > 1 => format!("{} · {}", l.name, tr("{} processes").replace("{}", &l.p.pids.len().to_string())),
        Some(l) => l.name.clone(),
        None => tr("{} processes").replace("{}", &n.to_string()),
    };
    ui.text(&say, foot.inset(12.0, 0.0), 12.5, 400, c.dim);
    a.cut_bottom(12.0);

    let s = &st.stats;
    let used = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
    for (n, mut r) in a.cut_bottom(74.0).columns(3, 10.0).into_iter().enumerate() {
        ui.card(r);
        r = r.inset(14.0, 10.0);
        let (name, value) = match n {
            0 => (tr("Processor"), percent(s.cpu)),
            1 => (tr("Memory"), format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total))),
            _ => (tr("Network"), format!("↓ {}  ↑ {}", speed(s.down), speed(s.up))),
        };
        let t = r.cut_top(18.0);
        ui.text(name, t, 12.0, 600, c.dim);
        ui.right(&value, t, 12.0, 600, c.text);
        r.cut_top(6.0);
        let line = |v: Vec<f32>| {
            let short = 60usize.saturating_sub(v.len());
            std::iter::repeat_n(0.0, short).chain(v).collect::<Vec<_>>()
        };
        match n {
            0 => ui.p.chart(r, &line(st.cpu.iter().copied().collect()), 2.0, load_color(&c, s.cpu), true),
            1 => {
                let b = rect(r.x, r.cy() - 4.0, r.w, 8.0);
                ui.p.fill(b, 4.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * used).max(8.0), b.h), 4.0, load_color(&c, used));
            }
            _ => {
                let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
                ui.p.chart(r, &line(st.traffic.iter().map(|t| t.0 / peak).collect()), 2.0, c.accent, true);
                ui.p.chart(r, &line(st.traffic.iter().map(|t| t.1 / peak).collect()), 2.0, c.good, false);
            }
        }
    }
    a.cut_bottom(10.0);
    if st.activity.list.is_empty() {
        if st.activity.all.is_empty() {
            return;
        }
        return ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Activity));
    }
    ui.out.body = Some((a, st.activity.list.len() as f32 * ROW + 6.0));
}
fn column(ui: &mut Ui, r: Rect, by: By, name: &str, right: bool) {
    let (on, c) = (ui.st.activity.by == by, ui.c);
    let (weight, col) = if on { (600, c.text) } else { (400, c.dim) };
    if right {
        ui.right(name, r, 12.0, weight, col);
    } else {
        ui.text(name, r, 12.0, weight, col);
    }
    ui.spot(rect(r.x - 6.0, r.y + 1.0, r.w + 12.0, r.h - 3.0), name, 8.0, Act::Order(by)).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    for (n, l) in st.activity.list.iter().enumerate() {
        let r = rect(a.x, a.y + 3.0 + n as f32 * ROW, a.w, ROW);
        let on = st.activity.chosen.as_ref() == Some(&l.p.exe);
        if on {
            // For the keyboard to bring it into view.
            ui.out.choice = Some((r.inset(0.0, 1.0), 11.0));
            ui.p.fill(r.inset(0.0, 1.0), 11.0, c.raised);
        }
        let (cpu, memory, disk) = (share(l.p.cpu), bytes(l.p.memory), if l.p.disk < 1024.0 { "–".into() } else { speed(l.p.disk) });
        let s = ui.spot(r.inset(0.0, 1.0), &l.name, 11.0, Act::PickProgram(l.p.exe.clone()));
        s.role = Role::Radio(on);
        s.detail = format!("{} {cpu}, {} {memory}", tr("Processor"), tr("Memory"));
        if !l.stays {
            s.alt = Act::Open(What::Menu(Menu::Program(l.p.exe.clone())));
        }
        if !ui.p.sees(r) {
            continue;
        }
        let mut q = r.inset(12.0, 0.0);
        for (v, by) in [(&disk, By::Disk), (&memory, By::Memory), (&cpu, By::Cpu)] {
            let lit = by == st.activity.by;
            ui.right(v, q.cut_right(COL), 12.5, if lit { 600 } else { 400 }, if lit { c.text } else { c.dim });
        }
        ui.picture(&l.icon, q.cut_left(24.0).center(24.0, 24.0));
        q.cut_left(11.0);
        if l.p.pids.len() > 1 {
            let t = l.p.pids.len().to_string();
            let w = ui.p.measure(&t, 11.0, 400);
            let x = (q.x + ui.p.measure(&l.name, 13.0, 400) + 8.0).min(q.right() - w - 6.0);
            ui.text(&t, rect(x, q.y, w + 6.0, q.h), 11.0, 400, c.faint);
            q.w = x - q.x - 6.0;
        }
        ui.text(&l.name, q, 13.0, 400, c.text);
    }
}
