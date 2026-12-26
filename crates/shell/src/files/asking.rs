//! The browser while a program waits for a file: a name to write, a kind to choose, and an answer to give.
use super::*;
use rancor_core::ask::{Ask, Wants};
use rancor_platform::dialogs::{self, Outcome};

pub struct Asking {
    pub a: Ask,
    pub name: TextBox,
    /// The answer is on its way.
    pub sent: bool,
    /// Whose window it is, to go back to.
    pub owner: Option<isize>,
    /// Where the name is written.
    pub field: Rect,
}
impl Asking {
    pub fn new(a: Ask) -> Asking {
        Asking { name: TextBox::new(&a.name), owner: dialogs::owner(a.window), a, sent: false, field: Rect::default() }
    }
}
/// The row with the answers.
const LOW: f32 = 58.0;

/// The folder it begins in. Some places are only named, in the language of Windows.
pub fn begin(a: &Ask) -> String {
    if Path::new(&a.folder).is_dir() {
        return a.folder.clone();
    }
    let known = [Known::Desktop, Known::Documents, Known::Downloads, Known::Pictures, Known::Music, Known::Videos];
    let named = known.into_iter().filter_map(folder::known).find(|d| Path::new(d).file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&a.folder)));
    named.or_else(|| folder::known(if a.wants == Wants::Open { Known::Downloads } else { Known::Documents })).unwrap_or_default()
}

impl Browser {
    pub(super) fn low(&self) -> f32 {
        if self.ask.is_some() {
            LOW
        } else {
            FOOT
        }
    }
    pub(super) fn saving(&self) -> bool {
        self.ask.as_ref().is_some_and(|q| q.a.wants == Wants::Save)
    }
    pub(super) fn keep_pins(&mut self) {
        self.keep.save();
        if self.keep.ask {
            let mut k = Keep::load(false);
            k.pins = self.keep.pins.clone();
            k.save();
        }
    }
    /// The window is up: now what takes a little longer to find out.
    pub(super) fn asked_at_last(&mut self, e: &Env) {
        let Some(q) = &self.ask else { return };
        // In tests who asks is on a desktop of its own, where it cannot be seen from here.
        if std::env::var_os("RANCOR_TEST").is_none() {
            self.s.timer(6, Some(250));
        }
        if q.a.wants == Wants::Open {
            let (h, w, link) = (self.h(), q.a.window, e.link.clone());
            util::thread("several", move || {
                let many = dialogs::several(w);
                link.send(move |a| {
                    if let Some(q) = a.browser(h).and_then(|(b, _)| b.ask.as_mut()) {
                        q.a.many = many;
                    }
                });
            });
        }
        if self.saving() {
            self.write_name(true);
        }
    }
    /// `stem`: choose the name without its ending, so that it can be written over.
    pub(super) fn write_name(&mut self, stem: bool) {
        let Some(q) = self.ask.as_ref().filter(|q| q.a.wants == Wants::Save) else { return };
        let mut t = q.name.clone();
        if stem {
            let n = t.text.rfind('.').filter(|n| *n > 0).map_or(t.text.chars().count(), |n| t.text[..n].chars().count());
            (t.anchor, t.caret) = (0, n);
        } else {
            t.select_all();
        }
        self.edit = Some(Edit { what: What::Name, text: t });
        self.dirty.field = true;
        self.dirty.bars = true;
    }
    fn written(&self) -> String {
        match (&self.edit, &self.ask) {
            (Some(Edit { what: What::Name, text }), _) => text.text.trim().into(),
            (_, Some(q)) => q.name.text.trim().into(),
            _ => String::new(),
        }
    }
    /// Only one thing, when the program can take only one.
    pub(super) fn allowed_picks(&self, p: Picks) -> Picks {
        match &self.ask {
            Some(q) if !q.a.many && p.set.len() > 1 => p.lead.or(p.set.first().copied()).map(Picks::one).unwrap_or_default(),
            _ => p,
        }
    }
    /// To save under a name that is there already, one points at it.
    pub(super) fn name_of_pick(&mut self) {
        if !self.saving() {
            return;
        }
        let name = match &self.chosen()[..] {
            [i] if !i.folder() => i.name.clone(),
            _ => return,
        };
        if let Some(q) = &mut self.ask {
            q.name = TextBox::new(&name);
            self.dirty.bars = true;
        }
    }
    /// What would be given, if there is anything.
    fn answer(&self) -> Vec<String> {
        let Some(q) = &self.ask else { return vec![] };
        match q.a.wants {
            Wants::Open => self.chosen().into_iter().filter(|i| !i.folder()).map(|i| i.path.clone()).collect(),
            Wants::Folder => match &self.chosen()[..] {
                [i] if i.folder() => vec![i.path.clone()],
                _ => self.dir().map(String::from).into_iter().collect(),
            },
            Wants::Save => {
                let n = self.written();
                let whole = Path::new(&n).is_absolute() && Path::new(&n).parent().is_some_and(|p| p.is_dir());
                match self.dir() {
                    _ if whole => vec![n],
                    Some(d) if allowed(&n) => vec![Path::new(d).join(n).to_string_lossy().into_owned()],
                    _ => vec![],
                }
            }
        }
    }
    pub(super) fn take(&mut self, e: &mut Env) -> Result<()> {
        // Pressed with a folder chosen, one wants to see what is in it.
        if let ([i], Some(q)) = (&self.chosen()[..], &self.ask) {
            if i.folder() && q.a.wants != Wants::Folder && !matches!(self.edit, Some(Edit { what: What::Name, .. })) {
                let d = i.path.clone();
                return self.go(e, Place::Dir(d));
            }
        }
        if self.saving() && Path::new(&self.written()).is_absolute() && Path::new(&self.written()).is_dir() {
            let d = self.written();
            return self.go(e, Place::Dir(d));
        }
        let paths = self.answer();
        let h = self.h();
        let Some(q) = self.ask.as_mut().filter(|q| !q.sent && !paths.is_empty()) else { return Ok(()) };
        q.sent = true;
        let (a, link) = (q.a.clone(), e.link.clone());
        self.s.hide();
        util::thread("answer", move || {
            // The question whether to replace something is Windows' own, and lies where our window was.
            let r = dialogs::answer(&a, &paths, crate::win::focus);
            link.send(move |app| {
                let Some((b, e)) = app.browser(h) else { return };
                match r {
                    Outcome::Taken => b.over(e),
                    Outcome::Back => {
                        if let Some(q) = &mut b.ask {
                            q.sent = false;
                        }
                        b.s.show();
                    }
                }
            });
        });
        Ok(())
    }
    /// Close it. Whoever asked gets nothing.
    pub(super) fn leave(&mut self, e: &mut Env) {
        match &mut self.ask {
            Some(q) if q.sent => {}
            Some(q) => {
                q.sent = true;
                dialogs::cancel(q.a.window);
                self.over(e);
            }
            None => e.wishes.push(Wish::Close(self.h())),
        }
    }
    fn over(&mut self, e: &mut Env) {
        self.s.hide();
        if let Some(o) = self.ask.as_ref().and_then(|q| q.owner) {
            crate::win::focus(o);
        }
        e.wishes.push(Wish::Close(self.h()));
    }
    pub(super) fn theirs(&mut self, e: &mut Env) {
        if let Some(q) = &mut self.ask {
            q.sent = true;
            dialogs::veil(q.a.window, false);
            self.s.hide();
            crate::win::focus(q.a.window);
            e.wishes.push(Wish::Close(self.h()));
        }
    }
    /// The program may have given up on it, or somebody has clicked the program and got a window nobody can see.
    pub(super) fn still_asked(&mut self, e: &mut Env) {
        let Some(q) = self.ask.as_ref().filter(|q| !q.sent) else { return };
        if !dialogs::there(q.a.window) {
            self.over(e);
        } else if crate::win::in_front() == q.a.window {
            self.s.show();
        }
    }
    pub(super) fn types_menu(&mut self, e: &Env) -> Result<()> {
        let Some(q) = &self.ask else { return Ok(()) };
        let v = q.a.types.iter().enumerate().map(|(n, t)| tick(n == q.a.at, &t.label, Do::Type(n))).collect();
        let r = self.foot.spots.iter().find(|s| s.act == Do::Types).map_or(Rect::default(), |s| s.r);
        self.pop(e, (r.x, r.y - 6.0), false, v)
    }
    pub(super) fn paint_answers(&mut self, e: &Env) -> Result<()> {
        let c = e.pal;
        let v = self.area();
        let low = self.low();
        let r = rect(v.x, self.s.hgt - low, v.w, low);
        let ready = !self.answer().is_empty() || matches!(&self.chosen()[..], [i] if i.folder());
        let writing = matches!(self.edit, Some(Edit { what: What::Name, .. }));
        let name = self.written();
        let n = self.chosen().len();
        let Some(q) = &self.ask else { return Ok(()) };
        let a = q.a.clone();
        let mut field = Rect::default();
        self.foot.paint(&self.s, r, |p, s| {
            p.fill(rect(r.x, r.y, r.w, 1.0), 0.0, c.line);
            let bar = |x: f32, w: f32| rect(x, r.cy() - 16.0, w, 32.0);
            // From the right: the answers.
            let yes = if a.button.is_empty() { tr("Open").to_string() } else { a.button.clone() };
            let w = (p.measure(&yes, 13.0, 600) + 36.0).clamp(84.0, 220.0);
            let ok = bar(r.right() - 14.0 - w, w);
            let ink = chosen_ink(c.accent);
            p.fill(ok, 16.0, if ready { ink } else { ink.alpha(0.35) });
            if ready {
                p.stroke_gradient(ok.inset(0.5, 0.5), 15.5, 1.0, &[(0.0, Color::WHITE.alpha(0.34)), (0.6, Color::WHITE.alpha(0.05)), (1.0, Color::WHITE.alpha(0.12))], true);
                spot(s, ok, 16.0, Do::Take);
            }
            p.text(&yes, ok.inset(8.0, 0.0), style(13.0, 600, Color::WHITE.alpha(if ready { 1.0 } else { 0.6 }), Align::Center));
            let no = tr("Cancel");
            let w = p.measure(no, 13.0, 500) + 34.0;
            let off = bar(ok.x - 10.0 - w, w);
            capsule(p, &c, off);
            p.text(no, off, style(13.0, 500, c.text, Align::Center));
            spot(s, off, 16.0, Do::Leave);
            let (mut x, right) = (r.x + 14.0, off.x - 14.0);
            // On the left the kind of file; before it the name, when there is one to write.
            let label = a.kind().map(|t| t.label.clone()).filter(|_| a.wants != Wants::Folder);
            let save = a.wants == Wants::Save;
            let kind = label.as_ref().map(|l| (p.measure(l, 13.0, 400) + 46.0).clamp(90.0, if save { 170.0 } else { 260.0 }));
            if save {
                let room = right - x - kind.map_or(0.0, |k| k + 10.0);
                let both = room > 150.0;
                field = bar(x, if both { room } else { right - x });
                if !writing {
                    p.fill(field, 9.0, if c.dark { Color::WHITE.alpha(0.075) } else { Color::WHITE.alpha(0.85) });
                    p.stroke(field.inset(0.5, 0.5), 8.5, 1.0, if c.dark { Color::WHITE.alpha(0.12) } else { Color::BLACK.alpha(0.10) });
                    let (t, col) = if name.is_empty() { (tr("Name"), c.faint) } else { (name.as_str(), c.text) };
                    p.text(t, field.inset(10.0, 0.0), style(13.0, 400, col, Align::Left));
                    spot(s, field, -1.0, Do::Name);
                }
                x = if both { field.right() + 10.0 } else { right };
            }
            if let (Some(l), Some(w)) = (&label, kind) {
                let w = w.min(right - x);
                if w > 60.0 {
                    let b = bar(x, w);
                    capsule(p, &c, b);
                    p.text(l, rect(b.x + 15.0, b.y, b.w - 42.0, b.h), style(13.0, 400, c.text, Align::Left));
                    p.icon(g::DOWN, rect(b.right() - 29.0, b.y, 20.0, b.h), 9.0, c.dim);
                    if a.types.len() > 1 {
                        spot(s, b, 16.0, Do::Types);
                    }
                    x = b.right() + 12.0;
                }
            }
            if n > 1 && right - x > 60.0 {
                let t = if rancor_core::i18n::polish() { format!("zaznaczono {n}") } else { format!("{n} selected") };
                p.text(&t, rect(x, r.y, right - x, r.h), style(12.0, 400, c.dim, Align::Left));
            }
        })?;
        if let Some(q) = &mut self.ask {
            if q.field != field {
                q.field = field;
                self.dirty.field = true;
                // It is painted right after this, in the same turn.
                self.paint_field(e)?;
            }
        }
        Ok(())
    }
}
