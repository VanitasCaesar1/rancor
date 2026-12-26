//! Folders next to each other: on the left the way to where one is, on the right what is in the
//! folder that is chosen, or what is known about the file. The column the keyboard is in is the
//! ordinary view of the window; the others only show, until they are clicked and take its place.
use super::*;
use rancor_core::listing::between;

/// How wide they may be made.
const WIDE: (f32, f32) = (150.0, 480.0);

pub(super) struct Col {
    pub dir: String,
    all: Vec<Item>,
    pub items: Vec<Item>,
    /// The one that leads on to the next column.
    lead: Option<String>,
    pub scroll: Scroll,
    _watch: Option<Watch>,
}
/// Which column is meant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Which {
    /// One on the way here, counted from the left.
    Way(usize),
    /// What is in the chosen folder.
    Next,
}

fn grid(w: f32, n: usize) -> Grid {
    Grid::list(w, n, ROW)
}

impl Browser {
    pub(super) fn in_columns(&self) -> bool {
        self.keep.view == View::Columns
    }
    /// Where a column begins, with the way there scrolled as far as it is.
    fn col_x(&self, i: usize) -> f32 {
        SIDE + i as f32 * self.keep.col - self.off
    }
    pub(super) fn main_col(&self) -> Rect {
        rect(self.col_x(self.cols.len()), 0.0, self.keep.col - 1.0, self.s.hgt.max(1.0))
    }
    /// Room for what is right of the one with the keyboard. Alone there, it takes all that is left.
    fn next_rect(&self) -> Rect {
        let x = self.col_x(self.cols.len() + 1);
        rect(x, 0.0, if self.next_col.is_some() { self.keep.col - 1.0 } else { (self.area().right() - x).max(self.keep.col) }, self.s.hgt.max(1.0))
    }
    pub(super) fn col_width(&mut self, w: f32) {
        self.keep.col = w.clamp(WIDE.0, WIDE.1).round();
    }
    /// The line between two columns at this point: how many are left of it.
    pub(super) fn on_line(&self, x: f32, y: f32) -> Option<usize> {
        let n = self.cols.len() + 1 + self.next_col.is_some() as usize;
        (self.in_columns() && y > self.pads().0 && y < self.s.hgt - self.low() && x > SIDE + 6.0).then(|| (1..=n).find(|i| (x - self.col_x(*i)).abs() < 4.0)).flatten()
    }
    /// The way to where we are begins at one of the places everybody knows, or at the disk.
    fn way_here(&self) -> Vec<String> {
        let Place::Dir(d) = &self.place else { return vec![] };
        let known = self.places.iter().filter_map(|p| if let Place::Dir(d) = &p.2 { Some(d) } else { None }).chain(&self.keep.pins);
        let mut v = between(known.map(String::as_str), d);
        v.pop();
        v
    }
    /// Without the columns at the sides; those that are needed come again.
    pub(super) fn clear_cols(&mut self) {
        for c in std::mem::take(&mut self.cols).into_iter().chain(self.next_col.take()) {
            self.drop_col(c);
        }
        self.info_of = None;
        let _ = self.info.layer.visual.SetIsVisible(false);
        for l in &self.lines {
            let _ = l.hide(Duration::ZERO);
        }
    }
    fn drop_col(&self, c: Col) {
        if let Ok(k) = self.page.Children() {
            let _ = k.Remove(&c.scroll.root);
            let _ = k.Remove(c.scroll.bar());
        }
    }
    fn make_col(&self, e: &Env, dir: String, lead: Option<String>) -> Result<Col> {
        let scroll = Scroll::new(&e.gfx, e.pal.dark)?;
        kit::above(&self.page, &scroll.root)?;
        kit::above(&self.page, scroll.bar())?;
        let (h, link, d) = (self.h(), e.link.clone(), dir.clone());
        let watch = folder::watch(&dir, move || {
            let d = d.clone();
            link.send(move |a| {
                if let Some((b, e)) = a.browser(h) {
                    b.ask_col(e, &d);
                }
            });
        });
        Ok(Col { dir, all: vec![], items: vec![], lead, scroll, _watch: watch })
    }
    /// The columns on the way here, all new.
    pub(super) fn fill_cols(&mut self, e: &Env) -> Result<()> {
        self.clear_cols();
        if !self.in_columns() {
            return Ok(());
        }
        let way = self.way_here();
        for (i, d) in way.iter().enumerate() {
            let lead = way.get(i + 1).cloned().or_else(|| self.dir().map(String::from));
            let c = self.make_col(e, d.clone(), lead)?;
            self.cols.push(c);
        }
        self.off = 0.0;
        self.fit_cols();
        for d in way {
            self.ask_col(e, &d);
        }
        Ok(())
    }
    pub(super) fn ask_col(&self, e: &Env, dir: &str) {
        let (h, link, dir) = (self.h(), e.link.clone(), dir.to_string());
        util::thread("list", move || {
            let r = folder::list(&dir).unwrap_or_default();
            link.send(move |a| {
                if let Some((b, _)) = a.browser(h) {
                    let (order, hidden) = (b.keep.order, b.keep.hidden);
                    if let Some(c) = b.cols.iter_mut().chain(&mut b.next_col).find(|c| same(&c.dir, &dir)) {
                        c.all = r;
                        c.arrange(order, hidden);
                        let _ = b.lay_cols(None);
                        b.show_leads();
                    }
                }
            });
        });
    }
    pub(super) fn arrange_cols(&mut self) {
        let (order, hidden) = (self.keep.order, self.keep.hidden);
        self.cols.iter_mut().chain(&mut self.next_col).for_each(|c| c.arrange(order, hidden));
    }
    /// The folder that was gone through is in sight.
    fn show_leads(&mut self) {
        let w = self.keep.col - 1.0;
        for c in &mut self.cols {
            if let Some(i) = c.lead.as_ref().and_then(|l| c.items.iter().position(|i| same(&i.path, l))) {
                let r = grid(w, c.items.len()).of(i);
                let _ = c.scroll.show(r.y - 6.0, r.bottom() + 6.0, None);
            }
        }
    }
    /// Move sideways only as far as is needed to see this column and the one after it.
    fn fit_cols(&mut self) {
        let (w, n, room) = (self.keep.col, self.cols.len() as f32, self.area().w);
        let right = (n + 2.0) * w - room;
        self.off = self.off.min(n * w).max(right.min(n * w)).max(0.0);
        // Nothing is left empty at the end.
        self.off = self.off.min(((n + 2.0) * w - room).max(0.0));
    }
    /// Put them where they belong.
    pub(super) fn lay_cols(&mut self, on: Option<rancor_motion::Spring>) -> Result<()> {
        if !self.in_columns() {
            return Ok(());
        }
        self.fit_cols();
        let (pads, k, w) = (self.pads(), self.s.scale, self.keep.col - 1.0);
        let xs: Vec<f32> = (0..=self.cols.len() + 1).map(|i| self.col_x(i)).collect();
        let high = self.s.hgt.max(1.0);
        for (c, x) in self.cols.iter_mut().zip(&xs) {
            c.scroll.slide(rect(*x, 0.0, w, high), pads, grid(w, c.items.len()).height(), k, on)?;
        }
        if let Some(c) = &mut self.next_col {
            c.scroll.slide(rect(xs[xs.len() - 1], 0.0, w, high), pads, grid(w, c.items.len()).height(), k, on)?;
        }
        self.scroll.slide(rect(xs[xs.len() - 2], 0.0, w, high), pads, self.grid.height(), k, on)?;
        let n = xs.len() - 1 + self.next_col.is_some() as usize;
        let at = |i: usize| rect((self.col_x(i) * k).round() - 1.0, (pads.0 * k).round(), 1.0, ((high - pads.0 - self.low()) * k).round());
        for (i, l) in self.lines.iter().enumerate() {
            // The first line has a column on its left.
            if i < n {
                l.go(at(i + 1), 0.0, on.filter(|_| l.at().is_some()), Duration::ZERO)?;
            } else {
                l.hide(Duration::ZERO)?;
            }
        }
        let r = self.next_rect();
        let x = (r.x * k).round();
        match on {
            Some(_) => go(&self.info.layer.visual, h!("Offset.X"), None, x, on, Duration::ZERO)?,
            None => self.info.layer.visual.SetOffset(Vector3 { X: x, Y: (pads.0 * k).round(), Z: 0.0 })?,
        }
        Ok(())
    }
    /// What is right of this column follows what is chosen in it.
    pub(super) fn update_next(&mut self, e: &mut Env) -> Result<()> {
        let one = match &self.chosen()[..] {
            [i] if self.place != Place::Bin => Some((*i).clone()),
            _ => None,
        };
        let on = e.motion.panel_calm();
        let folder = one.as_ref().filter(|i| i.folder()).map(|i| i.path.clone());
        let keep = self.next_col.as_ref().is_some_and(|c| folder.as_ref().is_some_and(|f| same(f, &c.dir)));
        if !keep {
            if let Some(c) = self.next_col.take() {
                self.drop_col(c);
            }
            if let Some(d) = folder {
                self.next_col = Some(self.make_col(e, d.clone(), None)?);
                // It is there at once, and does not come flying from somewhere.
                self.lay_cols(None)?;
                self.ask_col(e, &d);
            }
        }
        self.info_of = one.filter(|i| !i.folder());
        self.info.layer.visual.SetIsVisible(self.info_of.is_some())?;
        self.dirty.info = true;
        self.lay_cols(on)
    }
    /// The keyboard goes to another column. What was chosen there stays.
    pub(super) fn become_col(&mut self, e: &mut Env, w: Which) -> Result<()> {
        match w {
            Which::Way(i) => {
                let mut rest = self.cols.split_off(i).into_iter();
                let new = rest.next().unwrap();
                let main = self.swap_main(e, new)?;
                // The one after it is still what its chosen folder shows.
                let mut rest: Vec<Col> = rest.chain([main]).collect();
                let next = rest.remove(0);
                if let Some(c) = self.next_col.replace(next) {
                    self.drop_col(c);
                }
                rest.into_iter().for_each(|c| self.drop_col(c));
            }
            Which::Next => {
                let Some(new) = self.next_col.take() else { return Ok(()) };
                let was = self.swap_main(e, new)?;
                self.cols.push(was);
            }
        }
        self.settle_col(e)
    }
    /// Give this column to the window, and get the one it had.
    fn swap_main(&mut self, e: &mut Env, new: Col) -> Result<Col> {
        let lead = self.picks.lead.and_then(|i| self.items.get(i)).map(|i| i.path.clone());
        let dir = self.dir().unwrap_or("").to_string();
        self.turn += 1;
        self.close_edit();
        self.found.clear();
        self.names.clear();
        self.place = Place::Dir(new.dir);
        let was = Col {
            dir,
            all: std::mem::replace(&mut self.all, new.all),
            items: std::mem::replace(&mut self.items, new.items),
            lead,
            scroll: std::mem::replace(&mut self.scroll, new.scroll),
            _watch: self._watch.take(),
        };
        self.grid = grid(self.keep.col - 1.0, self.items.len());
        self.picks = new.lead.and_then(|l| self.items.iter().position(|i| same(&i.path, &l))).map(Picks::one).unwrap_or_default();
        (self.wait, self.failed, self.free) = (false, false, None);
        self.s.title(&self.title());
        self.watch_here(e);
        Ok(was)
    }
    fn settle_col(&mut self, e: &mut Env) -> Result<()> {
        self.scroll.spoil();
        self.cols.iter_mut().chain(&mut self.next_col).for_each(|c| c.scroll.spoil());
        self.dirty.side = true;
        self.dirty.bars = true;
        self.dirty.field = true;
        self.dirty.next = true;
        self.pointed.hide(Duration::ZERO)?;
        self.ask(e);
        Ok(())
    }
    /// To a folder that is in one of the columns already.
    pub(super) fn col_with(&self, d: &str) -> Option<Which> {
        if !self.in_columns() {
            return None;
        }
        if self.next_col.as_ref().is_some_and(|c| same(&c.dir, d)) {
            return Some(Which::Next);
        }
        self.cols.iter().position(|c| same(&c.dir, d)).map(Which::Way)
    }
    /// The other column at a point, and what of it is there.
    pub(super) fn other_at(&self, x: f32, y: f32) -> Option<(Which, Option<usize>, Rect)> {
        if !self.in_columns() || x < SIDE {
            return None;
        }
        let all = self.cols.iter().enumerate().map(|(i, c)| (Which::Way(i), c)).chain(self.next_col.iter().map(|c| (Which::Next, c)));
        for (w, c) in all {
            if let Some((a, b)) = c.scroll.inside(x, y) {
                let g = grid(self.keep.col - 1.0, c.items.len());
                let i = g.at(a, b);
                return Some((w, i, i.map_or(Rect::default(), |i| c.scroll.seen(g.of(i)))));
            }
        }
        None
    }
    pub(super) fn col(&self, w: Which) -> Option<&Col> {
        match w {
            Which::Way(i) => self.cols.get(i),
            Which::Next => self.next_col.as_ref(),
        }
    }
    /// The one the wheel turns over.
    pub(super) fn wheel_col(&mut self, x: f32) -> Option<&mut Scroll> {
        if !self.in_columns() {
            return None;
        }
        self.cols.iter_mut().chain(&mut self.next_col).map(|c| &mut c.scroll).find(|s| x >= s.view.x && x < s.view.right() && x >= SIDE)
    }
    pub(super) fn spoil_cols(&mut self) {
        self.cols.iter_mut().chain(&mut self.next_col).for_each(|c| c.scroll.spoil());
        self.dirty.info = true;
    }

    // Painting.

    pub(super) fn paint_cols(&mut self, e: &mut Env) -> Result<()> {
        if !self.in_columns() {
            return Ok(());
        }
        let px = self.thumb_px();
        let w = self.keep.col - 1.0;
        for c in self.cols.iter().chain(&self.next_col) {
            let g = grid(w, c.items.len());
            let (from, to) = c.scroll.alive();
            let thumbs: HashMap<usize, _> = g.between(from, to).filter_map(|i| Some((i, e.thumb(c.items.get(i)?, px)?))).collect();
            let lead = c.lead.as_ref().and_then(|l| c.items.iter().position(|i| same(&i.path, l)));
            let pal = e.pal;
            let grey = if pal.dark { rgb(0x47474b) } else { rgb(0xd6d6da) };
            c.scroll.paint(|p| {
                for i in g.between(from, to) {
                    let it = &c.items[i];
                    let on = (lead == Some(i)).then_some((grey, pal.text));
                    self.paint_row(e, p, it, g.of(i), thumbs.get(&i).map(|b| &**b), on, false);
                }
            })?;
        }
        if std::mem::take(&mut self.dirty.info) {
            self.paint_info(e)?;
        }
        Ok(())
    }
    /// One line of a column.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_row(&self, e: &Env, p: &Painter, it: &Item, r: Rect, t: Option<&rancor_compose::Bitmap>, on: Option<(Color, Color)>, named: bool) {
        let c = e.pal;
        let k = if it.hidden || self.cut.contains(&it.path) { 0.5 } else { 1.0 };
        if let Some((fill, _)) = on {
            p.fill(r.inset(0.0, 1.0), 7.0, fill);
        }
        let ink = on.map_or(c.text.alpha(k), |o| o.1);
        draw_picture(p, it, t, rect(r.x + 7.0, r.cy() - 10.0, 20.0, 20.0), k, None);
        if named {
            return;
        }
        let mut a = rect(r.x + 35.0, r.y, r.w - 43.0, r.h);
        if it.folder() {
            p.icon(g::RIGHT, a.cut_right(12.0), 8.0, if on.is_some() { ink.alpha(0.8) } else { c.faint });
        }
        let wide = dots(p, &c, e.tags.of(&it.path), a.right(), a.cy(), true, on.map(|o| o.0));
        a.w -= if wide > 0.0 { wide + 6.0 } else { 0.0 };
        p.text(it.shown(), a, style(13.0, 400, ink, Align::Left));
    }
    /// What is known about the chosen file.
    fn paint_info(&mut self, e: &mut Env) -> Result<()> {
        let Some(i) = self.info_of.clone() else { return Ok(()) };
        let c = e.pal;
        let k = self.s.scale;
        let r = self.next_rect();
        let (w, high) = (r.w.max(1.0), (self.s.hgt - self.pads().0 - self.low()).max(1.0));
        let side = (w - 48.0).min(high * 0.5).clamp(60.0, 320.0);
        let t = e.thumb(&i, (side * k).round() as u32);
        let now = util::local_now();
        let tags = e.tags.of(&i.path);
        let (h24, info) = (e.h24, &mut self.info);
        info.layer.paint(w, high, k, |p| {
            let pic = rect((w - side) / 2.0, 20.0, side, side);
            draw_picture(p, &i, t.as_deref(), pic, 1.0, None);
            let mut y = pic.bottom() + 18.0;
            let line = |p: &Painter, y: &mut f32, a: &str, b: &str| {
                p.text(a, rect(24.0, *y, 84.0, 20.0), style(12.0, 400, c.dim, Align::Left));
                p.text(b, rect(110.0, *y, w - 134.0, 20.0), style(12.0, 400, c.text, Align::Right));
                *y += 22.0;
            };
            for l in two_lines(p.shared(), i.shown(), (w - 48.0) * 0.84, 400).iter().filter(|l| !l.is_empty()) {
                p.text(l, rect(24.0, y, w - 48.0, 20.0), style(14.0, 600, c.text, Align::Center));
                y += 20.0;
            }
            p.text(&format!("{} · {}", i.kind.label(), bytes(i.size)), rect(24.0, y + 2.0, w - 48.0, 18.0), style(12.0, 400, c.dim, Align::Center));
            y += 34.0;
            p.fill(rect(24.0, y - 6.0, w - 48.0, 1.0), 0.0, c.line);
            line(p, &mut y, tr("Modified"), &when(i.modified, now, h24));
            line(p, &mut y, tr("Added"), &when(i.added, now, h24));
            for (_, t) in TAGS.iter().enumerate().filter(|(n, _)| tags & (1 << n) != 0) {
                p.fill(rect(25.0, y + 5.0, 10.0, 10.0), 5.0, rgb(t.1));
                p.text(tr(t.0), rect(42.0, y, w - 66.0, 20.0), style(12.0, 400, c.text, Align::Left));
                y += 21.0;
            }
        })
    }
}

impl Col {
    /// Is this the one the next column is about?
    pub fn leads(&self, i: usize) -> bool {
        self.lead.as_ref().zip(self.items.get(i)).is_some_and(|(l, i)| same(&i.path, l))
    }
    fn arrange(&mut self, order: Order, hidden: bool) {
        let mut v: Vec<Item> = self.all.iter().filter(|i| hidden || !i.hidden).cloned().collect();
        listing::sort(&mut v, order);
        self.items = v;
        self.scroll.spoil();
    }
}
