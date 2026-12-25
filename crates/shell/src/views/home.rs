//! The pill's main panel: music, timer, things kept, the day. Cards that show the latest of everything; the ones
//! with more to them open in place.
use super::bar::{greeting, music_color};
use crate::state::*;
use crate::ui::*;
use rancor_compose::Align;
use rancor_core::date::{clock, countdown, minutes};
use rancor_core::i18n::{capital, long_date, month, tr, weekday_short};
use rancor_core::stash::StashKind;
use rancor_core::{rect, Rect};

const W: f32 = 440.0;
const PAD: f32 = 16.0;
const GAP: f32 = 10.0;
const HEAD: f32 = 46.0;
pub const MEDIA: f32 = 92.0;
pub const TIMER: f32 = 56.0;
const TILE: f32 = 60.0;
const WEEK: f32 = 38.0;
const EVENT: f32 = 34.0;
/// Everything of the calendar's card but the weeks and the events.
const CALENDAR: f32 = 8.0 + 30.0 + 18.0 + 6.0 + 6.0 + 34.0 + 10.0;
/// A list that was opened needs at least this much.
const LIST: f32 = 300.0;

fn tabs(st: &State) -> Vec<Tab> {
    let h = &st.cfg.home;
    [(h.stash, Tab::Stash), (h.todo, Tab::Todo), (h.notifications, Tab::Notes)].into_iter().filter(|t| t.0).map(|t| t.1).collect()
}
/// The list that was opened, unless it has been switched off since.
fn opened(st: &State) -> Option<Tab> {
    tabs(st).into_iter().find(|t| *t == st.tab)
}
fn weeks(st: &State) -> usize {
    if !st.month {
        return 1;
    }
    let first = rancor_core::date::Date::new(st.day.y, st.day.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7)
}
/// The rows of cards with things kept. A whole month needs their place.
fn tiles(st: &State) -> Vec<Vec<Tab>> {
    if st.month && st.cfg.home.calendar {
        return vec![];
    }
    let (stash, rest): (Vec<Tab>, Vec<Tab>) = tabs(st).into_iter().partition(|t| *t == Tab::Stash);
    [stash, rest].into_iter().filter(|r| !r.is_empty()).collect()
}
/// How tall the upper part is, and the lower one that an opened list takes over.
fn parts(st: &State) -> (f32, f32) {
    let h = &st.cfg.home;
    let mut top = HEAD;
    if h.media && st.track.is_some() {
        top += GAP + MEDIA;
    }
    if h.timer {
        top += GAP + TIMER;
    }
    let mut low = tiles(st).len() as f32 * (GAP + TILE);
    if h.calendar {
        low += GAP + CALENDAR + weeks(st) as f32 * WEEK;
    }
    (top, low)
}
/// How many events there is room for. The panel never gets taller than the screen.
fn events(st: &State, ctx: Ctx) -> usize {
    let (top, low) = parts(st);
    let room = ctx.h - 24.0 - PAD * 2.0 - top - low;
    st.agenda(st.day).len().clamp(1, 4).min((room / EVENT).max(1.0) as usize)
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let (top, mut low) = parts(st);
    if st.cfg.home.calendar {
        low += events(st, ctx) as f32 * EVENT;
    }
    // Opening a list changes what is in the lower part and not its size, if it can be helped.
    if opened(st).is_some() {
        low = low.max(GAP + LIST);
    }
    (W, (PAD * 2.0 + top + low).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let h = &st.cfg.home;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(HEAD).inset(4.0, 0.0);
    let set = head.cut_right(30.0);
    ui.icon_button(rect(set.x, set.y + 2.0, 32.0, 32.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    head.cut_right(6.0);
    if let Some(r) = st.update.newer() {
        let b = head.cut_right(36.0).center(30.0, 30.0);
        ui.p.fill(b, 15.0, c.accent.alpha(0.18));
        ui.p.icon(g::DOWNLOAD, b, 14.0, c.accent);
        ui.spot(b, &tr("Update to {}").replace("{}", &r.version.to_string()), 15.0, Act::Open(What::Update));
        head.cut_right(8.0);
    }
    let time = st.clock(minutes(st.now));
    let w = ui.p.measure(&time, 28.0, 600) + 6.0;
    ui.right(&time, rect(head.right() - w, head.y, w, 36.0), 28.0, 600, c.text);
    head.cut_right(w + 10.0);
    ui.text(&greeting(st), rect(head.x, head.y, head.w, 24.0), 18.0, 600, c.text);
    let mut line = capital(&long_date(st.today()));
    // What comes next today.
    if let Some(e) = st.agenda(st.today()).iter().find(|e| e.0 > st.now) {
        line = format!("{line} · {} {}", e.2, st.clock(minutes(e.0)));
    }
    ui.text(&line, rect(head.x, head.y + 25.0, head.w, 18.0), 12.5, 400, c.dim);

    if h.media && st.track.is_some() {
        a.cut_top(GAP);
        media(ui, a.cut_top(MEDIA));
    }
    if h.timer {
        a.cut_top(GAP);
        timer(ui, a.cut_top(TIMER));
    }
    a.cut_top(GAP);
    if let Some(t) = opened(st) {
        return list(ui, a, t);
    }
    for row in tiles(st) {
        for (t, r) in row.iter().zip(a.cut_top(TILE).columns(row.len(), GAP)) {
            tile(ui, r, *t);
        }
        a.cut_top(GAP);
    }
    if h.calendar {
        let shown = events(st, ui.ctx);
        calendar(ui, a, shown);
    }
}

fn name(t: Tab) -> (char, &'static str) {
    match t {
        Tab::Stash => (g::STASH, tr("Stash")),
        Tab::Todo => (g::TODO, tr("To do")),
        _ => (g::BELL, tr("Notifications")),
    }
}
/// A card with the latest of a list; pressing it opens the list.
fn tile(ui: &mut Ui, r: Rect, t: Tab) {
    let (st, c) = (ui.st, ui.c);
    let (glyph, label) = name(t);
    let (count, latest) = match t {
        Tab::Stash => (st.stash.items.len(), st.stash.items.first().map(super::clips::title)),
        Tab::Todo => (st.todos.iter().filter(|t| !t.done).count(), st.todos.iter().find(|t| !t.done).map(|t| t.text.clone())),
        _ => (st.unread(), st.notes.first().map(|n| if n.title.is_empty() { n.app.clone() } else { format!("{}: {}", n.app, n.title) })),
    };
    let none = match t {
        Tab::Stash => tr("Nothing here yet"),
        Tab::Todo => tr("All done"),
        _ if st.notes_denied => tr("Open settings"),
        _ => tr("No notifications"),
    };
    ui.card(r);
    let line = latest.as_deref().unwrap_or(none);
    ui.spot(r, &format!("{label}, {count}. {line}"), 18.0, Act::Tab(t));
    let a = r.inset(14.0, 10.0);
    let mut top = rect(a.x, a.y, a.w, 17.0);
    ui.p.icon(glyph, top.cut_left(14.0), 12.5, c.dim);
    top.cut_left(7.0);
    ui.p.icon(g::RIGHT, top.cut_right(10.0), 8.5, c.faint);
    if count > 0 {
        top.cut_right(5.0);
        ui.right(&count.to_string(), top.cut_right(34.0), 12.0, 600, c.dim);
    }
    ui.text(label, top, 12.0, 400, c.dim);
    ui.text(line, rect(a.x, a.y + 20.0, a.w, 20.0), 13.5, 600, if latest.is_some() { c.text } else { c.faint });
}

/// One of the lists, in the place of the cards and the calendar.
fn list(ui: &mut Ui, r: Rect, on: Tab) {
    let st = ui.st;
    ui.card(r);
    let mut a = r.inset(8.0, 8.0);
    let mut head = a.cut_top(34.0);
    ui.icon_button(head.cut_left(34.0), g::BACK, tr("Back"), Act::Tab(Tab::All));
    head.cut_left(6.0);
    let items: Vec<_> = tabs(st)
        .into_iter()
        .map(|t| {
            let n = match t {
                Tab::Todo => st.todos.iter().filter(|t| !t.done).count(),
                Tab::Notes => st.unread(),
                _ => 0,
            };
            let name = name(t).1;
            (if n > 0 { format!("{name}  {n}") } else { name.to_string() }, t == on, Act::Tab(t))
        })
        .collect();
    ui.segments(head, &items);
    a.cut_top(8.0);
    if on == Tab::Todo {
        ui.field(a.cut_bottom(36.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 13.0);
        a.cut_bottom(6.0);
    }
    let rows = rows(st, on);
    if rows > 0 {
        let extra = if on == Tab::Todo { 0.0 } else { 34.0 };
        ui.out.body = Some((a, rows as f32 * row_height(on) + extra));
        return;
    }
    match on {
        Tab::Stash => ui.empty(a, g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you")),
        Tab::Todo => ui.empty(a, g::TODO, tr("All done"), tr("Write down what you must not forget")),
        _ if st.notes_denied => {
            ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::BELL, tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"));
            let b = rect(a.cx() - 80.0, a.cy() + 34.0, 160.0, 32.0);
            ui.button(b, None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-notifications".into()));
        }
        _ => ui.empty(a, g::BELL, tr("No notifications"), tr("Enjoy the quiet")),
    }
}

pub fn media(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let tint = music_color(st);
    ui.pane(r, 18.0, c.card);
    ui.p.fill_gradient(r, 18.0, &[(0.0, tint.alpha(0.30)), (0.7, tint.alpha(0.06)), (1.0, tint.alpha(0.03))], true);
    let mut a = r.inset(12.0, 12.0);
    let cover = a.cut_left(68.0);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 11.0, 1.0),
        None => {
            ui.p.fill(cover, 11.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(36.0, 36.0));
        }
    }
    a.cut_left(14.0);
    let mut top = a.cut_top(40.0);
    use rancor_platform::media::Cmd;
    let mut keys = top.cut_right(112.0);
    let [p, k, n] = [0; 3].map(|_| keys.cut_left(112.0 / 3.0).center(34.0, 34.0));
    if t.can_prev {
        ui.icon_button(p, g::PREV, tr("Previous"), Act::Media(Cmd::Prev));
    }
    ui.p.icon(if t.playing { g::PAUSE } else { g::PLAY }, k, 21.0, c.text);
    ui.spot(k, if t.playing { tr("Pause") } else { tr("Play") }, 17.0, Act::Media(Cmd::Toggle));
    if t.can_next {
        ui.icon_button(n, g::NEXT, tr("Next"), Act::Media(Cmd::Next));
    }
    if t.sources > 1 {
        ui.icon_button(top.cut_right(32.0).center(28.0, 28.0), g::CAST, tr("Another player"), Act::Media(Cmd::Other));
    }
    top.cut_right(6.0);
    ui.text(&t.title, rect(top.x, top.y, top.w, 21.0), 14.5, 600, c.text);
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(top.x, top.y + 20.0, top.w, 18.0), 12.5, 400, c.dim);
    if t.duration <= 0.0 {
        return;
    }
    let now = t.now();
    let mut low = a.cut_bottom(18.0);
    let w = ui.p.measure(&countdown(t.duration as i64), 11.0, 400) + 9.0;
    ui.text(&countdown(now as i64), low.cut_left(w), 11.0, 400, c.dim);
    ui.right(&countdown(t.duration as i64), low.cut_right(w), 11.0, 400, c.dim);
    let bar = rect(low.x, low.cy() - 2.0, low.w, 4.0);
    let v = ((now / t.duration) as f32).clamp(0.0, 1.0);
    ui.p.fill(bar, 2.0, c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, c.text.alpha(0.9));
    if t.can_seek {
        ui.p.circle(bar.x + bar.w * v, bar.cy(), 4.5, c.text);
        let s = ui.spot(low, tr("Position"), 0.0, Act::Slide(Slide::Seek));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

pub fn timer(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    if let Some(t) = &st.timer {
        ui.card(r);
        let mut a = r.inset(12.0, 10.0);
        let left = t.left().as_secs_f32();
        let ring = a.cut_left(34.0);
        ui.p.ring(ring.cx(), ring.cy(), 13.0, 3.2, left / t.total.max(1) as f32, c.accent, c.track);
        a.cut_left(10.0);
        ui.text(&countdown(left.ceil() as i64), a.cut_left(86.0), 20.0, 600, c.text);
        ui.icon_button(a.cut_right(34.0).center(34.0, 34.0), g::CLOSE, tr("End"), Act::TimerStop);
        a.cut_right(4.0);
        let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
        ui.icon_button(a.cut_right(34.0).center(34.0, 34.0), gl, l, Act::TimerPause);
        ui.text(if t.focus { tr("Focus: alerts are quiet") } else { tr("Timer") }, a, 12.5, 400, c.dim);
        return;
    }
    let [set, focus] = r.columns(2, GAP)[..] else { return };
    ui.card(set);
    let mut a = set.inset(12.0, 0.0);
    // Two usual lengths, or one's own.
    for n in [15, 5] {
        let b = a.cut_right(34.0).center(34.0, 28.0);
        ui.button(b, None, &n.to_string(), Kind::Normal, Act::Timer(n * 60)).label = format!("{} {n} min", tr("Timer"));
        a.cut_right(6.0);
    }
    ui.spot(a, tr("Set a timer"), 10.0, Act::Field(Field::Timer)).role = Role::Field;
    ui.p.icon(g::TIMER, a.cut_left(20.0), 16.0, c.dim);
    a.cut_left(9.0);
    ui.text(tr("Timer"), rect(a.x, a.y + 10.0, a.w, 16.0), 12.0, 400, c.dim);
    ui.edit(rect(a.x, a.y + 26.0, a.w, 20.0), Field::Timer, "1h 30", 13.5);

    ui.card(focus);
    ui.spot(focus, &format!("{} {} min", tr("Focus"), st.cfg.home.focus_minutes), 18.0, Act::Focus);
    let mut a = focus.inset(11.0, 0.0);
    let q = a.cut_left(34.0).center(34.0, 34.0);
    ui.p.circle(q.cx(), q.cy(), 17.0, c.accent);
    ui.p.icon(g::FOCUS, q, 16.0, c.on_accent);
    a.cut_left(10.0);
    ui.text(tr("Focus"), rect(a.x, a.y + 9.0, a.w, 19.0), 13.5, 600, c.text);
    ui.text(&format!("{} min", st.cfg.home.focus_minutes), rect(a.x, a.y + 28.0, a.w, 17.0), 12.0, 400, c.dim);
}

fn rows(st: &State, t: Tab) -> usize {
    match t {
        Tab::All => 0,
        Tab::Stash => st.stash.items.len(),
        Tab::Todo => st.todos.len(),
        Tab::Notes => st.notes.len(),
    }
}
fn row_height(t: Tab) -> f32 {
    match t {
        Tab::All => 0.0,
        Tab::Stash => 46.0,
        Tab::Todo => 36.0,
        Tab::Notes => 62.0,
    }
}
pub fn ago(st: &State, utc: i64) -> String {
    let s = (super::bar::utc(st) - utc).max(0);
    match s {
        0..=59 => tr("now").into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86399 => format!("{} h", s / 3600),
        _ => rancor_core::i18n::plural((s / 86400) as u64, "day", "days", ["dzień", "dni", "dni"]),
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = opened(st) else { return };
    let mut a = ui.p.area();
    let h = row_height(t);
    match t {
        Tab::All => {}
        Tab::Stash => {
            for i in &st.stash.items {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                let title = super::clips::title(i);
                let sub = if matches!(i.kind, StashKind::Code { .. }) { super::clips::about(i) } else { String::new() };
                let s = ui.spot(hit, &format!("{}: {title}", tr("Copy")), 12.0, Act::StashCopy(i.id));
                s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
                s.take = Some(i.id);
                r.cut_left(6.0);
                super::clips::tile(ui, i, r.cut_left(34.0).center(34.0, 34.0), 9.0);
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Delete"), Act::StashDelete(i.id));
                if i.pinned {
                    ui.p.icon(g::PIN, r.cut_right(20.0), 12.0, c.accent);
                }
                ui.right(&ago(st, i.at), r.cut_right(58.0), 11.5, 400, c.faint);
                r.cut_right(8.0);
                if sub.is_empty() {
                    ui.text(&title, r, 13.0, 400, c.text);
                } else {
                    ui.text(&title, rect(r.x, r.y + 5.0, r.w, 20.0), 14.0, 600, c.text);
                    ui.text(&sub, rect(r.x, r.y + 24.0, r.w, 16.0), 11.5, 400, c.dim);
                }
            }
            let [more, clear] = a.center(a.w.min(340.0), 28.0).columns(2, 8.0)[..] else { return };
            ui.button(more, None, tr("Show everything"), Kind::Quiet, Act::Open(What::Clips));
            ui.button(clear, None, tr("Clear everything"), Kind::Quiet, Act::StashClear);
        }
        Tab::Todo => {
            for (i, t) in st.todos.iter().enumerate() {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                let s = ui.spot(hit, &t.text, 10.0, Act::TodoDone(i));
                s.role = Role::Toggle(t.done);
                r.cut_left(8.0);
                let b = r.cut_left(20.0).center(18.0, 18.0);
                if t.done {
                    ui.p.fill(b, 6.0, c.accent);
                    ui.p.icon(g::CHECK, b, 11.0, c.on_accent);
                } else {
                    ui.p.stroke(b, 6.0, 1.6, c.faint);
                }
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
                ui.text(&t.text, r, 13.0, 400, if t.done { c.faint } else { c.text });
            }
        }
        Tab::Notes => {
            for n in &st.notes {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                ui.spot(hit, &format!("{}: {}. {}", n.app, n.title, n.body), 12.0, Act::NoteOpen(n.id));
                r.cut_left(8.0);
                ui.sender(n, r.cut_left(34.0).center(32.0, 32.0));
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
                ui.right(&ago(st, n.at), rect(r.right() - 60.0, r.y + 8.0, 56.0, 16.0), 11.5, 400, c.faint);
                ui.text(&n.title, rect(r.x, r.y + 6.0, r.w - 64.0, 20.0), 13.0, 600, c.text);
                let body = if n.body.is_empty() { n.app.clone() } else { n.body.replace('\n', " ") };
                ui.p.text(&body, rect(r.x, r.y + 25.0, r.w, 32.0), rancor_compose::TextStyle { size: 12.0, weight: 400, align: Align::Left, color: c.dim, wrap: true });
            }
            ui.button(a.center(170.0, 28.0), None, tr("Clear everything"), Kind::Quiet, Act::NotesClear);
        }
    }
}

/// How high the calendar is with room for so many events.
pub fn calendar_height(st: &State, events: usize) -> f32 {
    CALENDAR + weeks(st) as f32 * WEEK + events as f32 * EVENT
}
pub fn calendar(ui: &mut Ui, r: Rect, shown: usize) {
    let (st, c) = (ui.st, ui.c);
    let monday = st.cfg.general.week_starts_monday;
    let today = st.today();
    ui.card(r);
    let mut a = r.inset(12.0, 8.0);
    let mut head = a.cut_top(30.0);
    let step = |n: i64| Act::Day(if st.month { st.day.add_months(n as i32) } else { st.day.add(n * 7) });
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Later"), step(1));
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Earlier"), step(-1));
    if st.day != today {
        ui.button(head.cut_right(68.0).inset(2.0, 2.0), None, tr("Today"), Kind::Normal, Act::Day(today));
    }
    let title = format!("{} {}", month(st.day.m), st.day.y);
    let w = ui.p.measure(&title, 13.5, 600) + 30.0;
    let mut t = head.cut_left(w + 6.0);
    ui.spot(t.inset(0.0, 2.0), tr("Whole month"), 9.0, Act::Month).role = Role::Toggle(st.month);
    t.cut_left(6.0);
    ui.p.icon(g::DOWN, t.cut_right(20.0), 9.0, c.dim);
    ui.text(&title, t, 13.5, 600, c.text);

    let first = if st.month { rancor_core::date::Date::new(st.day.y, st.day.m, 1) } else { st.day }.week_start(monday);
    for (i, r) in a.cut_top(18.0).columns(7, 4.0).into_iter().enumerate() {
        ui.center(weekday_short(first.add(i as i64).weekday()).trim_end_matches('.'), r, 11.0, 400, c.faint);
    }
    for week in 0..weeks(st) {
        for (i, r) in a.cut_top(WEEK).columns(7, 4.0).into_iter().enumerate() {
            let d = first.add((week * 7 + i) as i64);
            let on = d == st.day;
            let q = r.center(34.0, 34.0);
            if on {
                ui.p.fill(q, 17.0, c.accent);
            } else if d == today {
                ui.p.stroke(q, 17.0, 1.5, c.accent);
            }
            let col = if on {
                c.on_accent
            } else if st.month && d.m != st.day.m {
                c.faint
            } else {
                c.text
            };
            let n = st.agenda(d).len().min(3);
            ui.center(&d.d.to_string(), rect(q.x, q.y - if n > 0 { 2.0 } else { 0.0 }, q.w, q.h), 13.5, 600, col);
            for k in 0..n {
                ui.p.circle(q.cx() + (k as f32 - (n as f32 - 1.0) / 2.0) * 5.0, q.bottom() - 6.0, 1.6, if on { c.on_accent } else { c.accent });
            }
            ui.spot(q, &long_date(d), 17.0, Act::Day(d)).role = Role::Radio(on);
        }
    }
    a.cut_top(6.0);
    let list = st.agenda(st.day);
    if list.is_empty() {
        ui.text(tr("Nothing planned"), a.cut_top(EVENT).inset(6.0, 0.0), 13.0, 400, c.dim);
    }
    for (i, (start, end, title, place, own)) in list.iter().take(shown).enumerate() {
        let mut r = a.cut_top(EVENT).inset(6.0, 0.0);
        if i > 0 {
            ui.p.fill(rect(r.x, r.y, r.w, 1.0), 0.0, c.track);
        }
        let all_day = end - start >= 86400 || minutes(*start) == 0 && (own.is_some() || end > start && minutes(*end) == 0);
        let past = if all_day { st.day < today } else { *end.max(start) < st.now };
        ui.p.fill(rect(r.x, r.y + 9.0, 3.0, r.h - 18.0), 1.5, if past { c.faint } else { c.accent });
        r.cut_left(12.0);
        let when = if all_day { tr("All day").to_string() } else { clock(minutes(*start), st.h24()) };
        ui.text(&when, r.cut_left(64.0), 12.5, 400, c.dim);
        if let Some(k) = own {
            ui.icon_button(r.cut_right(28.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::EventDelete(*k));
        }
        if i + 1 == shown && list.len() > shown {
            ui.right(&format!("+{}", list.len() - shown), r.cut_right(34.0).inset(6.0, 0.0), 12.0, 600, c.dim);
        }
        let w = ui.p.measure(title, 13.0, 600).min(r.w);
        ui.text(title, r, 13.0, 600, if past { c.dim } else { c.text });
        if !place.is_empty() && r.w - w > 60.0 {
            ui.text(place, rect(r.x + w + 10.0, r.y, r.w - w - 18.0, r.h), 12.0, 400, c.faint);
        }
    }
    a.cut_top(6.0);
    let hint = if st.day == today { tr("Add to today: lunch 13:00") } else { tr("Add to this day: lunch 13:00") };
    ui.field(a.cut_top(34.0), Field::Agenda, hint, Some(g::ADD), 13.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rancor_core::ics::Event;

    #[test]
    fn nothing_falls_off_a_small_screen() {
        let look = rancor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false };
        let mut st = State::new(Default::default(), look);
        st.track = Some(rancor_platform::media::Track {
            app: String::new(),
            title: "Song".into(),
            artist: String::new(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 10.0,
            at: std::time::Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: true,
            sources: 1,
        });
        st.day = st.today();
        let at = st.day.at(600);
        st.events = (0..6).map(|i| Event { title: format!("{i}"), place: String::new(), start: at + i * 60, end: at + i * 60 + 60, all_day: false }).collect();
        for h in [720.0, 1080.0] {
            let ctx = Ctx { apps: 10, monitor: 1, w: 1280.0, h };
            for month in [false, true] {
                st.month = month;
                let (top, low) = parts(&st);
                let n = events(&st, ctx);
                assert!(n >= 1 && PAD * 2.0 + top + low + n as f32 * EVENT <= h - 24.0, "{h} {month} {n}");
                assert!(h < 1000.0 || n == 4);
            }
            // Opening a list does not make the panel jump.
            st.month = false;
            let before = size(&st, ctx);
            st.tab = Tab::Todo;
            assert_eq!(before, size(&st, ctx));
            st.tab = Tab::All;
        }
    }
}
