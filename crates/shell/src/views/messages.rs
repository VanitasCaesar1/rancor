//! What comes from the iPhone: who is calling, the messages, and the page of the settings about it.
use super::settings::List;
use crate::phone::Dial;
use crate::state::*;
use crate::ui::*;
use rancor_compose::{Align, TextStyle};
use rancor_core::color::{rgb, Color};
use rancor_core::date::{minutes, Date};
use rancor_core::i18n::{capital, long_date, tr, weekday_short};
use rancor_core::phone::map::Message;
use rancor_core::{rect, Rect};
use rancor_platform::phone::{Failed, Place, Shut};

const GREEN: Color = rgb(0x30d158);
const RED: Color = rgb(0xff453a);
const SENT: Color = rgb(0x0a84ff);

/// A person: the first letters of the name on a colour of their own.
fn face(ui: &Ui, name: &str, r: Rect) {
    const ALL: [u32; 8] = [0x5e5ce6, 0xff9f0a, 0x30b0c7, 0xff375f, 0x34c759, 0xbf5af2, 0x0a84ff, 0xa2845e];
    let col = rgb(ALL[name.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize)) % ALL.len()]);
    ui.p.fill_gradient(r, r.h / 2.0, &[(0.0, col.mix(Color::WHITE, 0.28)), (1.0, col.mix(Color::BLACK, 0.08))], false);
    let letters: String = name.split_whitespace().filter_map(|w| w.chars().next()).filter(|c| c.is_alphabetic()).take(2).flat_map(|c| c.to_uppercase()).collect();
    if letters.is_empty() {
        ui.p.icon(g::PERSON, r, r.h * 0.5, Color::WHITE);
    } else {
        ui.center(&letters, r, r.h * 0.4, 600, Color::WHITE);
    }
}

/// The receiver of a telephone, lying down or, with `up`, as one lifts it.
fn receiver(ui: &Ui, r: Rect, up: bool) {
    let (sin, cos) = if up { (-135.0_f32).to_radians().sin_cos() } else { (0.0, 1.0) };
    let at = |v: &[(f32, f32)]| v.iter().map(|(x, y)| (r.cx() + x * cos - y * sin, r.cy() + x * sin + y * cos)).collect::<Vec<_>>();
    let back: Vec<(f32, f32)> = (0..=12).map(|i| (i as f32 / 6.0 - 1.0) * 7.0).map(|x| (x, 0.075 * x * x - 2.4)).collect();
    ui.p.pen(&at(&back), 3.6, Color::WHITE);
    for x in [-6.9, 6.9] {
        ui.p.pen(&at(&[(x, 1.0), (x * 0.97, 2.6)]), 4.8, Color::WHITE);
    }
}
/// Somebody calls: who it is, and the two buttons everybody knows.
pub(super) fn call(f: &mut super::bar::Flow, st: &State) {
    let Some(k) = &st.phone.call else { return };
    let c = f.c;
    f.gap(14.0);
    f.add(38.0, |ui, r| face(ui, &k.who, r.center(38.0, 38.0)));
    f.gap(12.0);
    let on = if k.app.is_empty() { st.phone.called() } else { k.app.clone() };
    let say = if k.talking { tr("On your iPhone").to_string() } else { on };
    let w = f.sh.measure(&k.who, 14.5, 600, None).0.max(f.sh.measure(&say, 12.5, 400, None).0).clamp(120.0, 260.0).ceil() + 2.0;
    f.add(w, |ui, r| {
        ui.text(&say, rect(r.x, 11.0, r.w, 18.0), 12.5, 400, c.dim);
        ui.text(&k.who, rect(r.x, 29.0, r.w, 21.0), 14.5, 600, c.text);
    });
    f.gap(22.0);
    let button = |f: &mut super::bar::Flow, up, col, name, yes| {
        f.add(38.0, |ui, r| {
            let r = r.center(38.0, 38.0);
            ui.p.fill(r, 19.0, col);
            receiver(ui, r, up);
            ui.spot(r, name, 19.0, Act::Phone(Dial::Answer(yes)));
        });
    };
    if k.no || k.talking {
        button(f, false, RED, if k.talking { tr("End") } else { tr("Decline") }, false);
    }
    if k.yes {
        f.gap(10.0);
        button(f, true, GREEN, tr("Accept"), true);
    }
    f.gap(12.0);
}

const PAD: f32 = 16.0;
const LIST: f32 = 264.0;
const ROW: f32 = 60.0;
pub fn size(ctx: Ctx) -> (f32, f32) {
    (860.0_f32.min(ctx.w - 24.0), 640.0_f32.min(ctx.h - 90.0))
}
/// When it was: the time today, the day this week, the date before that.
fn when(st: &State, at: i64) -> String {
    let (d, today) = (Date::of(at), st.today());
    if d == today {
        st.clock(minutes(at))
    } else if d > today.add(-6) {
        weekday_short(d.weekday()).to_string()
    } else {
        format!("{}.{:02}", d.d, d.m)
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let p = &st.phone;
    let whole = ui.p.area();
    let mut a = whole;
    let mut left = a.cut_left(LIST + 2.0 * PAD).inset(PAD, 14.0);
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut head = left.cut_top(34.0);
    if p.loading {
        ui.p.icon(g::REFRESH, head.cut_right(28.0), 13.0, c.faint);
    } else {
        ui.icon_button(head.cut_right(28.0).center(28.0, 28.0), g::REFRESH, tr("Look for new messages"), Act::Phone(Dial::Messages));
    }
    ui.text(tr("Messages"), head, 17.0, 600, c.text);
    left.cut_top(6.0);
    ui.field(left.cut_top(34.0), Field::Talks, tr("Name or number"), Some(g::SEARCH), 13.0);
    left.cut_top(10.0);
    // What the phone is up to stands at the bottom.
    let foot = left.cut_bottom(20.0);
    let (col, say) = match p.place {
        Place::Here => (GREEN, p.battery.map_or(p.called(), |b| format!("{} · {b}%", p.called()))),
        _ => (c.faint, state(st)),
    };
    ui.p.circle(foot.x + 6.0, foot.cy(), 3.5, col);
    ui.text(&say, rect(foot.x + 17.0, foot.y, foot.w - 17.0, foot.h), 12.0, 400, c.dim);
    left.cut_bottom(6.0);
    let found = p.found(st.draft(Field::Talks));
    if found.is_empty() && !p.talks.is_empty() {
        ui.center(tr("Nothing found"), left.cut_top(60.0), 12.5, 400, c.faint);
    }
    for (who, last) in found {
        if left.h < ROW {
            break;
        }
        let r = left.cut_top(ROW).inset(0.0, 1.0);
        let on = p.who.as_ref() == Some(&who);
        if on {
            ui.p.fill(r, 13.0, c.raised);
        }
        let name = p.person(&who);
        let s = ui.spot(r, &name, 13.0, Act::Phone(Dial::Talk(Some(who.clone()))));
        s.role = Role::Radio(on);
        s.detail = last.map_or(String::new(), |m| m.text.clone());
        let mut q = r.inset(9.0, 0.0);
        face(ui, &name, q.cut_left(38.0).center(38.0, 38.0));
        q.cut_left(10.0);
        let mut top = rect(q.x, q.y + 10.0, q.w, 18.0);
        if let Some(m) = last {
            let t = when(st, m.at);
            let w = ui.p.measure(&t, 11.0, 400) + 6.0;
            ui.right(&t, top.cut_right(w), 11.0, 400, c.faint);
            let new = !m.mine && !m.read;
            ui.text(&p.text(m).replace('\n', " "), rect(q.x, q.y + 28.0, q.w - if new { 14.0 } else { 0.0 }, 17.0), 12.0, if new { 600 } else { 400 }, if new { c.text } else { c.dim });
            if new {
                ui.p.circle(q.right() - 5.0, q.y + 37.0, 4.0, SENT);
            }
        } else {
            ui.text(&who, rect(q.x, q.y + 28.0, q.w, 17.0), 12.0, 400, c.dim);
        }
        ui.text(&name, top, 13.0, 600, c.text);
    }

    let mut a = a.inset(22.0, 14.0);
    let mut head = a.cut_top(34.0);
    ui.icon_button(head.cut_right(32.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    let Some(who) = &p.who else { return nothing(ui, a) };
    let name = p.person(who);
    let w = ui.p.measure(&name, 15.0, 600).min(head.w * 0.6) + 10.0;
    ui.text(&name, head.cut_left(w), 15.0, 600, c.text);
    if name != *who {
        ui.text(who, rect(head.x, head.y + 1.0, head.w, head.h), 12.0, 400, c.faint);
    }
    a.cut_top(4.0);
    let mut low = a.cut_bottom(36.0);
    let ready = p.place == Place::Here && !st.draft(Field::Reply).trim().is_empty();
    let b = low.cut_right(36.0);
    low.cut_right(8.0);
    ui.p.fill(b, 18.0, if ready { SENT } else { c.track });
    ui.p.icon(g::SEND, b.offset(-1.0, 0.5), 15.0, if ready { Color::WHITE } else { c.faint });
    if ready {
        ui.spot(b, tr("Send"), 18.0, Act::Submit(Field::Reply));
    }
    ui.field(low, Field::Reply, tr("Message"), None, 13.5);
    a.cut_bottom(8.0);
    if p.unsent {
        let mut r = a.cut_bottom(28.0);
        let w = ui.p.measure(tr("Try again"), 12.0, 600) + 24.0;
        ui.button(r.cut_right(w).center(w, 26.0), None, tr("Try again"), Kind::Normal, Act::Phone(Dial::Again));
        ui.text(tr("The iPhone did not take the message"), r, 12.5, 600, c.bad);
        a.cut_bottom(4.0);
    }
    let all = p.said(who);
    if all.is_empty() {
        return ui.empty(a, g::CHAT, tr("Nothing here yet"), tr("The iPhone decides whether it goes out as iMessage or SMS"));
    }
    let (_, h) = place(ui, &all, a.w);
    // A few of them stand at the bottom, next to where one writes.
    if h < a.h {
        a.cut_top(a.h - h);
    }
    ui.out.body = Some((a, h));
    ui.out.tail = Some(who.clone());
}
/// Nobody is chosen.
fn nothing(ui: &mut Ui, a: Rect) {
    let p = &ui.st.phone;
    let mid = |ui: &mut Ui, label: &str, act: Act| {
        let w = ui.p.measure(label, 13.0, 600) + 40.0;
        ui.button(rect(a.cx() - w / 2.0, a.cy() + 44.0, w, 32.0), None, label, Kind::Normal, act);
    };
    match (p.place, p.shut) {
        (Place::Here, None) => ui.empty(a, g::CHAT, if p.talks.is_empty() && p.loading { tr("Fetching the messages…") } else { tr("Choose somebody") }, ""),
        (Place::Here, Some(Shut::Closed)) => {
            ui.empty(a, g::LOCK, tr("The iPhone does not show its messages yet"), tr("On it: Settings, Bluetooth, the ⓘ next to this computer, “Show Notifications”"));
            mid(ui, tr("Try again"), Act::Phone(Dial::Messages));
        }
        _ => {
            ui.empty(a, g::PHONE, &state(ui.st), "");
            mid(ui, tr("iPhone settings"), Act::Open(What::Settings(Page::Phone)));
        }
    }
}

enum Piece<'a> {
    /// When what follows was said.
    Time(i64),
    Said(&'a Message, &'a str, f32),
}
const LINE: f32 = 13.5;
/// Where everything goes, and how high it is together.
fn place<'a>(ui: &Ui<'a, '_>, all: &[&'a Message], w: f32) -> (Vec<(Rect, Piece<'a>)>, f32) {
    let p = &ui.st.phone;
    let (mut y, mut out) = (4.0, vec![]);
    let mut before: Option<&Message> = None;
    for m in all {
        if before.is_none_or(|b| m.at - b.at > 3600) {
            y += if before.is_some() { 12.0 } else { 0.0 };
            out.push((rect(0.0, y, w, 18.0), Piece::Time(m.at)));
            y += 24.0;
        } else {
            y += if before.is_some_and(|b| b.mine == m.mine) { 2.5 } else { 9.0 };
        }
        let text = p.text(m).trim();
        let most = (w * 0.68).floor();
        let one = ui.p.measure(text, LINE, 400);
        let (tw, th) = if one <= most && !text.contains('\n') { (one.ceil(), 19.0) } else { (most, ui.p.height(text, LINE, 400, most).ceil()) };
        let (bw, bh) = ((tw + 27.0).max(38.0), th + 13.0);
        out.push((rect(if m.mine { w - bw } else { 0.0 }, y, bw, bh), Piece::Said(m, text, tw)));
        y += bh;
        before = Some(m);
    }
    (out, y + 6.0)
}
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(who) = &st.phone.who else { return };
    let a = ui.p.area();
    let (all, _) = place(ui, &st.phone.said(who), a.w);
    for (r, piece) in all {
        let r = r.offset(a.x, a.y);
        if !ui.p.sees(r) {
            continue;
        }
        match piece {
            Piece::Time(at) => {
                let d = Date::of(at);
                let day = if d == st.today() { tr("Today").to_string() } else { capital(&long_date(d)) };
                ui.center(&format!("{day}, {}", st.clock(minutes(at))), r, 11.0, 600, c.faint);
            }
            Piece::Said(m, text, tw) => {
                let sent = !m.handle.is_empty();
                ui.p.fill(r, 17.0_f32.min(r.h / 2.0), if m.mine { SENT.alpha(if sent { 1.0 } else { 0.55 }) } else { c.track });
                let empty = text.is_empty();
                let say = if empty { tr("Picture or attachment") } else { text };
                let col = if m.mine { Color::WHITE } else { c.text };
                ui.p.text(
                    say,
                    rect(r.x + 13.5, r.y + 6.5, tw + 2.0, r.h - 13.0),
                    TextStyle { size: LINE, weight: 400, align: Align::Left, color: if empty { col.alpha(0.6) } else { col }, wrap: true },
                );
                if !empty {
                    ui.spot(r, &format!("{}: {text}", tr("Copy")), 17.0, Act::Copy(text.to_string()));
                }
            }
        }
    }
}

/// How it stands with the phone, in a few words.
fn state(st: &State) -> String {
    match st.phone.place {
        _ if !st.cfg.phone.on => tr("Switched off in the settings").into(),
        Place::NoBluetooth => tr("Bluetooth is off").into(),
        Place::None => tr("No iPhone yet").into(),
        Place::Away => tr("Not nearby").into(),
        Place::Joining => tr("Connecting…").into(),
        Place::Closed => tr("It keeps its notifications to itself").into(),
        Place::Here => tr("Connected").into(),
    }
}
pub(super) fn page(l: &mut List) {
    link(l);
    if !l.ui.st.cfg.phone.on {
        files(l);
    }
}
/// Files and texts through a page in the net at home. It works with every phone.
fn files(l: &mut List) {
    use crate::share::Hand;
    let st = l.ui.st;
    let s = &st.shared;
    l.section(tr("Files over Wi-Fi"));
    l.toggle(tr("A page for the phone"), tr("Send photos, files and texts both ways. For every phone, in the browser it has"), st.cfg.share.on, |c| c.share.on ^= true);
    if !st.cfg.share.on {
        return;
    }
    if let Some(r) = l.block(172.0) {
        let ui = &mut *l.ui;
        let c = ui.c;
        ui.card(r);
        let mut a = r.inset(14.0, 14.0);
        let pic = a.cut_left(a.h);
        a.cut_left(20.0);
        match &s.code {
            Some(q) => super::live::code(ui, q, pic, 13.0),
            None => {
                ui.p.fill(pic, 13.0, c.track);
                ui.p.icon(g::PHONE, pic, 30.0, c.dim);
            }
        }
        let (title, sub) = match &s.address {
            _ if s.failed => (tr("Windows did not let the page start"), ""),
            None => (tr("This computer is not in a network"), ""),
            _ if s.open() => (tr("The phone is on the page"), tr("Files from there go to your downloads, texts to the clipboard.")),
            _ => (tr("Point the camera of the phone at it"), tr("Files from there go to your downloads, texts to the clipboard.")),
        };
        ui.text(title, a.cut_top(24.0), 14.0, 600, c.text);
        ui.para(sub, a.cut_top(54.0), 12.5, c.dim);
        if let Some(link) = &s.address {
            let b = a.cut_bottom(32.0);
            let w = (ui.p.measure(tr("Copy the address"), 13.0, 600) + 32.0).min(b.w);
            ui.button(rect(b.x, b.y, w, b.h), None, tr("Copy the address"), Kind::Normal, Act::Copy(link.clone()));
        }
    }
    l.note(tr("Windows asks once whether Rancor may be reached: allow it for private networks. Only those who have this address get in, and only from the same Wi-Fi. It is not encrypted, so use it at home and not in a café."));
    if s.public {
        l.button(
            tr("Windows takes this network for a public one"),
            tr("Its firewall then keeps the phone out. If it is yours, make it a private one"),
            tr("Open"),
            Act::Url("ms-settings:network".into()),
        );
    }
    l.button(tr("A new address"), tr("The old one stops working"), tr("Change"), Act::Share(Hand::Fresh));
}
fn link(l: &mut List) {
    let st = l.ui.st;
    let (cfg, p) = (&st.cfg.phone, &st.phone);
    l.toggle(tr("An iPhone next to this computer"), tr("Notifications, calls, music and messages over Bluetooth. Nothing is installed on it"), cfg.on, |c| c.phone.on ^= true);
    if !cfg.on {
        l.note(tr("Everything stays between the two of them: no account, no internet. It works while the iPhone is in the same room."));
        return;
    }
    let sub = match (p.place, p.battery) {
        (Place::Here, Some(b)) => format!("{} · {b}%", state(st)),
        _ => state(st),
    };
    let (label, act) = match p.place {
        Place::NoBluetooth => (tr("Switch it on"), Act::Bluetooth(true)),
        _ if p.meeting => ("", Act::None),
        Place::None => (tr("Connect…"), Act::Phone(Dial::Meet(true))),
        Place::Away | Place::Closed => (tr("Try again"), Act::Phone(Dial::Retry)),
        _ => ("", Act::None),
    };
    l.item(g::PHONE, p.place == Place::Here, &p.called(), &sub, label, act);
    if p.place == Place::Closed {
        l.note(tr("On the iPhone: Settings, Bluetooth, the ⓘ next to this computer. Switch on “Share System Notifications”."));
    }
    if let Some((name, pin)) = &p.pin {
        l.section(tr("Is it the same one?"));
        if let Some(r) = l.block(if pin.is_empty() { 82.0 } else { 134.0 }) {
            let ui = &mut *l.ui;
            let c = ui.c;
            ui.card(r);
            let mut a = r.inset(16.0, 14.0);
            let mut low = a.cut_bottom(32.0);
            if !pin.is_empty() {
                ui.center(&super::bar::spaced(pin), a.cut_top(44.0), 34.0, 600, c.text);
            }
            let say = if pin.is_empty() { tr("{} wants to connect") } else { tr("{} shows the same number") };
            ui.center(&say.replace("{}", name), a.cut_top(22.0), 13.0, 400, c.dim);
            let w = (low.w - 10.0) / 2.0;
            ui.button(low.cut_left(w), None, tr("No"), Kind::Normal, Act::Phone(Dial::Same(false)));
            low.cut_left(10.0);
            ui.button(low, None, tr("Yes, connect"), Kind::Primary, Act::Phone(Dial::Same(true)));
        }
    } else if p.meeting {
        l.section(tr("Connect"));
        l.note(tr("1. On the iPhone, open Settings and then Bluetooth, and leave it open."));
        l.note(tr("2. Choose the iPhone here, or the name of this computer there."));
        l.note(tr("3. Both show a number. If it is the same, agree to it on both."));
        for n in &p.near {
            l.item(g::PHONE, false, &n.name, "", if p.pairing { "" } else { tr("Connect") }, Act::Phone(Dial::Near(n.id.clone())));
        }
        if p.near.is_empty() {
            l.item(g::BLUETOOTH, true, if p.pairing { tr("Connecting…") } else { tr("Looking for it…") }, "", tr("Cancel"), Act::Phone(Dial::Meet(false)));
        }
        if let Some(f) = p.failed {
            l.note(match f {
                Failed::Refused => tr("It said no. Try again and agree on both of them."),
                Failed::Late => tr("It took too long. Leave the Bluetooth settings open on the iPhone and try again."),
                Failed::Stale => tr("One of them still remembers the other. Remove this computer on the iPhone and the iPhone in the Bluetooth settings of Windows, then try again."),
                Failed::Other(_) => tr("That did not work. Switch Bluetooth on the iPhone off and on, and try again."),
            });
        }
        if p.hidden {
            l.note(tr("The Bluetooth of this computer cannot be found by an iPhone, so choose the iPhone here."));
        }
    }
    files(l);
    l.section(tr("What comes over"));
    l.toggle(tr("Notifications"), tr("Dismissed here, they are gone there as well"), cfg.notes, |c| c.phone.notes ^= true);
    l.toggle(tr("Calls"), tr("Accept or decline them. The sound stays on the iPhone, Windows lets nobody else have it"), cfg.calls, |c| c.phone.calls ^= true);
    l.toggle(tr("Music"), tr("What plays there, when nothing plays here"), cfg.music, |c| c.phone.music ^= true);
    l.toggle(tr("Battery"), "", cfg.battery, |c| c.phone.battery ^= true);
    l.toggle(tr("Messages"), tr("Read and write them. Without groups and pictures, those the iPhone keeps"), cfg.messages, |c| c.phone.messages ^= true);
    l.toggle(tr("Pictures of apps and songs"), tr("From the App Store. Apple learns which ones are asked for"), cfg.pictures, |c| c.phone.pictures ^= true);
    l.section(tr("On the iPhone"));
    l.note(tr("Settings, Bluetooth, the ⓘ next to this computer: “Share System Notifications” for notifications, calls and music, “Show Notifications” for messages and “Sync Contacts” for names. After it was restarted, unlock it once."));
    if p.place == Place::Here {
        if cfg.messages {
            l.link(tr("Open the messages"), "", Act::Open(What::Messages));
        }
        if !p.meeting {
            l.link(tr("Connect another iPhone"), "", Act::Phone(Dial::Meet(true)));
        }
    }
    l.link(tr("Bluetooth settings of Windows"), tr("To remove an iPhone for good"), Act::Url("ms-settings:bluetooth".into()));
}
