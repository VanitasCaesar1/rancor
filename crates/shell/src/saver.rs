//! The lock screen: the wallpaper, a clock of glass, what plays and what comes next. Windows starts it when nobody has
//! touched the computer for a while, and asks for the PIN when somebody does. It stands still between two minutes, so it
//! costs next to nothing.
use crate::ui::g;
use crate::win::{self, Ev};
use rancor_compose::glass::{ease, fade, go, scale, span};
use rancor_compose::{Align, Bitmap, Gfx, Layer, Painter, TextStyle};
use rancor_core::color::Color;
use rancor_core::config::{Clock, Config, Lang};
use rancor_core::date::{self, Date};
use rancor_core::i18n::{long_date, set_polish, tr};
use rancor_core::store::{self, Glance};
use rancor_core::{rect, Rect};
use rancor_motion::Spring;
use rancor_platform::image::Pixels;
use rancor_platform::media::{self, Track};
use rancor_platform::util::{hwnd, monitors, Monitor};
use rancor_platform::{power, util, wallpaper};
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// Everything is laid out for a screen this high.
const HIGH: f32 = 900.0;
/// The blurred picture is this much smaller than the screen.
const SMALL: u32 = 8;
const TIME: f32 = 192.0;
const OUT: Duration = Duration::from_millis(220);

/// What there is to show on the screen with the clock.
pub struct Scene {
    /// Its size in units, and how many pixels one of them has.
    w: f32,
    k: f32,
    soft: Pixels,
    now: i64,
    h24: bool,
    glance: Glance,
    track: Option<Track>,
    cover: Option<Rc<Bitmap>>,
    battery: Option<power::Battery>,
}

fn white(size: f32, weight: u16, a: f32, align: Align) -> TextStyle {
    TextStyle { size, weight, align, color: Color::WHITE.alpha(a), wrap: false }
}
/// Text that stays readable on any picture.
fn text(p: &Painter, s: &str, r: Rect, t: TextStyle) {
    for (dy, a) in [(1.0, 0.22), (2.0, 0.10)] {
        p.text(s, r.offset(0.0, dy), TextStyle { color: Color::BLACK.alpha(a), ..t });
    }
    p.text(s, r, t);
}

impl Scene {
    fn clock(&self) -> String {
        let t = date::clock(date::minutes(self.now), self.h24);
        // Morning or afternoon is clear to whoever looks at it.
        t.trim_end_matches(|c: char| c.is_alphabetic() || c == '.' || c == ' ' || c == '\u{a0}').to_string()
    }
    /// A piece of glass on the wallpaper.
    fn pane(&self, p: &Painter, r: Rect, at: Rect, radius: f32) {
        let q = self.k / SMALL as f32;
        let cut = self.soft.cut(rect(at.x * q, at.y * q, at.w * q, at.h * q));
        p.image(&Bitmap::new(cut.w, cut.h, cut.bgra), r, radius, 1.0);
        p.fill(r, radius, Color::WHITE.alpha(0.10));
        p.fill(r, radius, Color::BLACK.alpha(0.16));
        let w = |a: f32| Color::WHITE.alpha(a);
        p.stroke_gradient(r, radius, 1.2, &[(0.0, w(0.62)), (0.3, w(0.14)), (0.7, w(0.06)), (1.0, w(0.34))], true);
    }

    /// The clock and how large its picture is, in pixels.
    fn digits(&self, gfx: &Gfx) -> Result<(Rect, Pixels)> {
        let s = self.clock();
        let (tw, th) = gfx.shared.measure(&s, TIME, 600, None);
        // Room for the shadow.
        let room = 24.0;
        let r = rect((self.w - tw) / 2.0 - room, 112.0, tw + 2.0 * room, th + room);
        let (w, h) = ((r.w * self.k).ceil() as u32, (r.h * self.k).ceil() as u32);
        let mask = gfx.offscreen(w, h, self.k, |p| p.text(&s, rect(0.0, 0.0, r.w, th), white(TIME, 600, 1.0, Align::Center)))?;
        Ok((r, glass(Pixels { w, h, bgra: mask }, &self.soft, (r.x * self.k, r.y * self.k), self.k)))
    }
    /// The date over the clock.
    fn head(&self, p: &Painter) {
        let a = p.area();
        p.icon(g::LOCK, rect(0.0, 0.0, a.w, 20.0), 16.0, Color::WHITE.alpha(0.9));
        text(p, &rancor_core::i18n::capital(&long_date(Date::of(self.now))), rect(0.0, 30.0, a.w, 32.0), white(23.0, 600, 0.94, Align::Center));
    }
    fn cards(&self) -> Vec<(String, String, String)> {
        let mut v = vec![];
        if let Some((sky, warm, town)) = &self.glance.weather {
            v.push((sky.clone(), warm.clone(), town.clone()));
        }
        let all = |e: &&(i64, i64, String, String)| e.1 - e.0 >= 86400;
        let soon = || self.glance.events.iter().filter(|e| e.1.max(e.0 + 900) > self.now && e.0 < self.now + 86400);
        // What has a time comes before what lasts all day.
        let soon = soon().find(|e| !all(e)).or_else(|| soon().next());
        if let Some(e) = soon {
            let (day, today) = (Date::of(e.0), Date::of(self.now));
            let at = match (all(&e), day == today || e.0 < self.now) {
                (true, true) => tr("Today").to_string(),
                (true, false) => tr("Tomorrow").to_string(),
                (_, true) => date::clock(date::minutes(e.0), self.h24),
                _ => format!("{}, {}", tr("Tomorrow"), date::clock(date::minutes(e.0), self.h24)),
            };
            v.push((g::CALENDAR.to_string(), e.2.clone(), if e.3.is_empty() { at } else { format!("{at} · {}", e.3) }));
        }
        if let Some(b) = &self.battery {
            let step = (b.percent as usize / 10).min(10);
            let sign = if b.charging { g::CHARGING[step] } else { g::BATTERY[step] };
            v.push((sign.to_string(), format!("{}%", b.percent), if b.charging { tr("Charging") } else { tr("Battery") }.to_string()));
        }
        v
    }
    /// The row under the clock, painted into its own place.
    fn row(&self, p: &Painter, at: Rect) {
        const H: f32 = 62.0;
        const GAP: f32 = 12.0;
        let cards = self.cards();
        let wide: Vec<f32> = cards.iter().map(|c| (p.measure(&c.1, 16.0, 600).max(p.measure(&c.2, 12.5, 400)) + 74.0).clamp(128.0, 300.0)).collect();
        let mut x = (at.w - wide.iter().sum::<f32>() - GAP * (wide.len().max(1) - 1) as f32) / 2.0;
        for ((sign, big, small), w) in cards.iter().zip(wide) {
            let r = rect(x, 0.0, w, H);
            self.pane(p, r, r.offset(at.x, at.y), 24.0);
            let i = rect(r.x + 14.0, r.y, 34.0, H);
            match sign.chars().next() {
                // One of the signs of Windows.
                Some(c) if ('\u{e000}'..'\u{f900}').contains(&c) => p.icon(c, i, 24.0, Color::WHITE),
                _ => p.text(sign, i, white(27.0, 400, 1.0, Align::Center)),
            }
            p.text(big, rect(r.x + 58.0, r.y + 10.0, w - 70.0, 23.0), white(16.0, 600, 1.0, Align::Left));
            p.text(small, rect(r.x + 58.0, r.y + 33.0, w - 70.0, 18.0), white(12.5, 400, 0.78, Align::Left));
            x += w + GAP;
        }
    }
    fn music(&self, p: &Painter, at: Rect) {
        let Some(t) = &self.track else { return };
        let a = p.area();
        self.pane(p, a, at, 28.0);
        let c = rect(14.0, 14.0, a.h - 28.0, a.h - 28.0);
        match &self.cover {
            Some(b) => p.image_fit(b, c, 1.0),
            None => {
                p.fill(c, 14.0, Color::WHITE.alpha(0.16));
                p.icon(g::MUSIC, c, 24.0, Color::WHITE.alpha(0.8));
            }
        }
        let r = rect(c.right() + 14.0, 0.0, a.w - c.right() - 32.0, a.h);
        p.text(&t.title, rect(r.x, 15.0, r.w, 22.0), white(15.5, 600, 1.0, Align::Left));
        p.text(&t.artist, rect(r.x, 37.0, r.w, 19.0), white(13.0, 400, 0.78, Align::Left));
        if t.duration > 0.0 {
            let line = rect(r.x, a.h - 23.0, r.w, 5.0);
            p.fill(line, 2.5, Color::WHITE.alpha(0.22));
            p.fill(rect(line.x, line.y, (line.w * (t.now() / t.duration) as f32).max(5.0), line.h), 2.5, Color::WHITE.alpha(0.92));
        }
    }
    fn places(&self) -> [Rect; 3] {
        [rect(0.0, 62.0, self.w, 70.0), rect(0.0, 372.0, self.w, 64.0), rect((self.w - 430.0) / 2.0, HIGH - 92.0 - 64.0, 430.0, 92.0)]
    }
}

/// Letters of glass: `m` holds them in white. Light bends at their edges and catches there.
fn glass(m: Pixels, soft: &Pixels, at: (f32, f32), k: f32) -> Pixels {
    let (w, h) = (m.w as usize, m.h as usize);
    let blurred = |r: f32| {
        let mut b = Pixels { w: m.w, h: m.h, bgra: m.bgra.clone() };
        b.blur((r * k).round().max(1.0) as usize);
        b.bgra
    };
    // How the surface leans: steep at the edge, flat in the middle.
    let (rim, bend, shade) = (blurred(0.9), blurred(4.0), blurred(7.0));
    let a = |v: &[u8], x: usize, y: usize| v[(y * w + x) * 4 + 3] as f32 / 255.0;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let alpha = m.bgra[i + 3] as f32 / 255.0;
            // The shadow lies a little lower.
            let dark = 0.30 * a(&shade, x, y.saturating_sub((4.0 * k) as usize));
            let mut px = [0.0f32; 3];
            if alpha > 0.0 {
                let lean = |v: &[u8]| {
                    let gx = a(v, (x + 2).min(w - 1), y) - a(v, x.saturating_sub(2), y);
                    let gy = a(v, x, (y + 2).min(h - 1)) - a(v, x, y.saturating_sub(2));
                    (gx, gy, (gx * gx + gy * gy).sqrt())
                };
                let ((gx, gy, _), (rx, ry, steep)) = (lean(&bend), lean(&rim));
                // What is behind it, seen through the bent edge.
                let reach = 150.0 * k;
                let sx = ((at.0 + x as f32 + gx * reach) / SMALL as f32).clamp(0.0, soft.w as f32 - 1.0) as usize;
                let sy = ((at.1 + y as f32 + gy * reach) / SMALL as f32).clamp(0.0, soft.h as f32 - 1.0) as usize;
                let s = (sy * soft.w as usize + sx) * 4;
                // The light comes from the upper left; a little of it leaves at the opposite edge.
                let lit = if steep > 0.001 { (rx * 0.6 + ry * 0.8) / steep } else { 0.0 };
                let edge = (steep * 1.35).min(1.0).powi(2);
                let shine = edge * (0.25 + lit.max(0.0) * 0.75 + (-lit).max(0.0) * 0.5);
                // Brighter at the top than at the bottom.
                let milk = 0.62 - 0.24 * y as f32 / h as f32;
                for (c, p) in px.iter_mut().enumerate() {
                    let behind = (soft.bgra[s + c] as f32 / 255.0 * 1.12).min(1.0);
                    let body = behind + (1.0 - behind) * milk;
                    *p = body + (1.0 - body) * shine;
                }
            }
            // Letters over their shadow, premultiplied.
            for c in 0..3 {
                out[i + c] = (px[c] * alpha * 255.0) as u8;
            }
            out[i + 3] = ((alpha + dark * (1.0 - alpha)) * 255.0) as u8;
        }
    }
    Pixels { w: m.w, h: m.h, bgra: out }
}

/// One screen, and what is on it. Only the first has the clock.
struct Board {
    win: isize,
    root: ContainerVisual,
    _wall: Layer,
    _target: DesktopWindowTarget,
}
impl Drop for Board {
    fn drop(&mut self) {
        win::destroy(self.win);
    }
}
fn soften(wall: &Pixels) -> Pixels {
    let mut s = wall.shrink((wall.w / SMALL).max(1), (wall.h / SMALL).max(1));
    s.blur(7);
    s
}

impl Board {
    fn new(gfx: &Rc<Gfx>, m: &Monitor, wall: &Pixels, calm: bool) -> Result<Board> {
        let win = win::board(m.x, m.y, m.w, m.h)?;
        let c = &gfx.compositor;
        let (w, h) = (m.w as f32, m.h as f32);
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(win), true)? };
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2 { X: w, Y: h })?;
        target.SetRoot(&root)?;
        let l = gfx.layer()?;
        let b = Bitmap::new(wall.w, wall.h, wall.bgra.clone());
        l.paint(w, h, 1.0, |p| {
            p.image(&b, rect(0.0, 0.0, w, h), 0.0, 1.0);
            // The words are at the top and at the bottom.
            let d = |a: f32| Color::BLACK.alpha(a);
            p.fill_gradient(rect(0.0, 0.0, w, h), 0.0, &[(0.0, d(0.34)), (0.42, d(0.06)), (0.7, d(0.04)), (1.0, d(0.36))], false);
        })?;
        l.stretch()?;
        root.Children()?.InsertAtTop(&l.visual)?;
        if !calm {
            // It settles like something that was let go.
            l.visual.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
            let soft = ease(c)?;
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, Vector3 { X: 1.09, Y: 1.09, Z: 1.0 })?;
            a.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 1.0, Y: 1.0, Z: 1.0 }, &soft)?;
            a.SetDuration(span(Duration::from_millis(2600)))?;
            l.visual.StartAnimation(h!("Scale"), &a)?;
        }
        fade(&root, Some(0.0), 1.0, Duration::from_millis(520), Duration::ZERO)?;
        Ok(Board { win, root, _wall: l, _target: target })
    }
}

/// What lies on the wallpaper of the first screen.
struct Words {
    gfx: Rc<Gfx>,
    all: ContainerVisual,
    head: Layer,
    row: Layer,
    music: Layer,
    time: Option<Layer>,
    /// The minute that is on its way out.
    gone: Option<Layer>,
    calm: bool,
}
impl Words {
    fn new(gfx: &Rc<Gfx>, on: &Board, calm: bool) -> Result<Words> {
        let all = gfx.compositor.CreateContainerVisual()?;
        on.root.Children()?.InsertAtTop(&all)?;
        let w = Words { gfx: gfx.clone(), all, head: gfx.layer()?, row: gfx.layer()?, music: gfx.layer()?, time: None, gone: None, calm };
        for (i, l) in [&w.head, &w.row, &w.music].into_iter().enumerate() {
            w.all.Children()?.InsertAtTop(&l.visual)?;
            w.come(&l.visual, 120 + 90 * i as u64)?;
        }
        Ok(w)
    }
    fn come(&self, v: &SpriteVisual, after: u64) -> Result<()> {
        let after = Duration::from_millis(after);
        fade(v, Some(0.0), 1.0, Duration::from_millis(420), after)
    }
    fn place(&self, l: &Layer, r: Rect, k: f32) -> Result<()> {
        l.visual.SetOffset(Vector3 { X: (r.x * k).round(), Y: (r.y * k).round(), Z: 0.0 })
    }
    fn minute(&mut self, s: &Scene) -> Result<()> {
        let [head, row, _] = s.places();
        self.head.paint(head.w, head.h, s.k, |p| s.head(p))?;
        self.place(&self.head, head, s.k)?;
        self.row.paint(row.w, row.h, s.k, |p| s.row(p, row))?;
        self.place(&self.row, row, s.k)?;
        let (r, px) = s.digits(&self.gfx)?;
        let b = Bitmap::new(px.w, px.h, px.bgra);
        let l = self.gfx.layer()?;
        let (w, h) = (b.w as f32, b.h as f32);
        l.paint(w, h, 1.0, |p| p.image(&b, rect(0.0, 0.0, w, h), 0.0, 1.0))?;
        self.place(&l, r, s.k)?;
        self.all.Children()?.InsertAtTop(&l.visual)?;
        l.visual.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
        if let Some(old) = self.gone.take() {
            self.all.Children()?.Remove(&old.visual)?;
        }
        let quick = Duration::from_millis(380);
        match self.time.take() {
            Some(old) => {
                fade(&l.visual, Some(0.0), 1.0, quick, Duration::ZERO)?;
                fade(&old.visual, None, 0.0, quick, Duration::from_millis(60))?;
                self.gone = Some(old);
            }
            None => {
                fade(&l.visual, Some(0.0), 1.0, Duration::from_millis(420), Duration::from_millis(60))?;
                if !self.calm {
                    scale(&l.visual, Some(1.16), 1.0, Some(Spring::new(9.0, 0.82)), Duration::from_millis(60))?;
                }
            }
        }
        self.time = Some(l);
        // The same bright spots in the same place for hours are bad for some screens.
        let n = date::minutes(s.now) as f32;
        let by = |f: f32| ((n * f).sin() * 5.0 * s.k).round();
        if !self.calm {
            go(&self.all, h!("Offset.X"), None, by(2.4), Some(Spring::new(3.0, 1.0)), Duration::ZERO)?;
            go(&self.all, h!("Offset.Y"), None, by(1.7), Some(Spring::new(3.0, 1.0)), Duration::ZERO)?;
        }
        Ok(())
    }
    fn song(&self, s: &Scene, was: bool) -> Result<()> {
        let r = s.places()[2];
        if s.track.is_some() {
            self.music.paint(r.w, r.h, s.k, |p| s.music(p, r))?;
            self.place(&self.music, r, s.k)?;
        }
        if was != s.track.is_some() {
            fade(&self.music.visual, None, if was { 0.0 } else { 1.0 }, Duration::from_millis(300), Duration::ZERO)?;
        }
        Ok(())
    }
}

/// With the edges of the cover round.
fn cover(p: &Arc<Pixels>) -> Rc<Bitmap> {
    let mut p = p.shrink(p.w.min(256), p.h.min(256));
    let q = p.w.min(p.h) as f32 * 0.17;
    p.round(q);
    Bitmap::new(p.w, p.h, p.bgra)
}

fn pump() -> Option<Ev> {
    let mut m = MSG::default();
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    win::next()
}

pub fn run() -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
    let _queue = unsafe { CreateDispatcherQueueController(options)? };
    win::register()?;
    let look = util::system_look();
    let cfg = Config::load(&crate::app::file("config.toml"));
    set_polish(match cfg.general.language {
        Lang::Auto => look.polish,
        l => l == Lang::Pl,
    });
    let gfx = Gfx::new()?;
    gfx.shared.set_family(&cfg.look.font);
    let calm = !look.animations;
    let mut boards = vec![];
    let mut first = None;
    for m in monitors() {
        let wall = wallpaper::pixels(&wallpaper::current(m.x + m.w / 2, m.y + m.h / 2), m.w as u32, m.h as u32);
        boards.push(Board::new(&gfx, &m, &wall, calm)?);
        first.get_or_insert_with(|| (m.clone(), soften(&wall)));
    }
    let Some((m, soft)) = first else { return Ok(()) };
    let glance = || {
        let mut g: Glance = store::load(&crate::app::file("glance.json"));
        if !cfg.lock.weather {
            g.weather = None;
        }
        if !cfg.lock.agenda {
            g.events.clear();
        }
        g
    };
    let k = m.h as f32 / HIGH;
    let h24 = match cfg.general.clock {
        Clock::Auto => look.h24,
        c => c == Clock::H24,
    };
    let mut s = Scene { w: m.w as f32 / k, k, soft, now: util::local_now(), h24, glance: glance(), track: None, cover: None, battery: power::battery() };
    let mut words = Words::new(&gfx, &boards[0], calm)?;
    words.minute(&s)?;
    for b in &boards {
        win::visible(b.win, true);
        win::raise(b.win);
    }
    unsafe {
        ShowCursor(false);
        let _ = SetForegroundWindow(hwnd(boards[0].win));
        let _ = SetFocus(Some(hwnd(boards[0].win)));
    }
    let (tx, songs) = channel();
    let host = boards[0].win;
    let _media = cfg.lock.music.then(|| {
        media::start(Arc::new(move |t| {
            if tx.send(t).is_ok() {
                win::nudge(host);
            }
        }))
    });

    let since = Instant::now();
    let mut from: Option<(isize, i32, i32)> = None;
    let mut second = Instant::now();
    'all: loop {
        while let Some(e) = pump() {
            // Showing it makes the pointer enter it, which is nobody's doing.
            let early = since.elapsed() < Duration::from_millis(600);
            let leave = match e {
                Ev::Move(h, x, y) => match from {
                    Some((w, a, b)) if w == h && !early => (x - a).abs() + (y - b).abs() > 8,
                    _ => {
                        from = Some((h, x, y));
                        false
                    }
                },
                Ev::Press(..) | Ev::Wheel(..) | Ev::Key(_) => !early,
                Ev::Display | Ev::Ending => true,
                _ => false,
            };
            if leave {
                break 'all;
            }
        }
        if let Some(t) = songs.try_iter().last() {
            let was = s.track.is_some();
            s.track = t.filter(|t| t.playing || was);
            s.cover = s.track.as_ref().and_then(|t| t.cover.as_ref()).map(cover);
            words.song(&s, was)?;
        }
        let now = util::local_now();
        if now.div_euclid(60) != s.now.div_euclid(60) {
            s.now = now;
            (s.glance, s.battery) = (glance(), power::battery());
            words.minute(&s)?;
        }
        let runs = s.track.as_ref().is_some_and(|t| t.playing && t.duration > 0.0);
        if runs && second.elapsed() >= Duration::from_secs(1) {
            second = Instant::now();
            words.song(&s, true)?;
        }
        let wait = if runs { 1000 } else { (60 - now.rem_euclid(60)) as u32 * 1000 + 30 };
        unsafe {
            MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
    for b in &boards {
        fade(&b.root, None, 0.0, OUT, Duration::ZERO)?;
    }
    let end = Instant::now() + OUT;
    while Instant::now() < end {
        while pump().is_some() {}
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// How it looks, for pictures of it.
pub fn picture(gfx: &Gfx, wall: &Pixels, song: Option<Track>) -> Result<Pixels> {
    let (w, h, k) = (wall.w, wall.h, wall.h as f32 / HIGH);
    let now = Date::new(2026, 9, 9).at(9 * 60 + 41);
    let glance = Glance { weather: Some(("⛅".into(), "17°".into(), "Kraków".into())), events: vec![(now + 1140, now + 4740, "Design review".into(), "Small room".into())] };
    let cover = song.as_ref().and_then(|t| t.cover.as_ref()).map(cover);
    let battery = Some(power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: None });
    let s = Scene { w: w as f32 / k, k, soft: soften(wall), now, h24: true, glance, track: song, cover, battery };
    let (r, px) = s.digits(gfx)?;
    let (b, d) = (Bitmap::new(w, h, wall.bgra.clone()), Bitmap::new(px.w, px.h, px.bgra));
    let bgra = gfx.offscreen(w, h, k, |p| {
        let a = p.area();
        p.image(&b, a, 0.0, 1.0);
        let c = |a: f32| Color::BLACK.alpha(a);
        p.fill_gradient(a, 0.0, &[(0.0, c(0.34)), (0.42, c(0.06)), (0.7, c(0.04)), (1.0, c(0.36))], false);
        p.image(&d, rect(r.x, r.y, d.w as f32 / k, d.h as f32 / k), 0.0, 1.0);
        let [head, row, music] = s.places();
        p.inner(head, |p| s.head(p));
        p.inner(row, |p| s.row(p, row));
        p.inner(music, |p| s.music(p, music));
    })?;
    Ok(Pixels { w, h, bgra })
}
