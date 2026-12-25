//! Pictures of files that have none of their own: folders, sheets of paper, disks.
use rancor_compose::{Align, Painter, TextStyle};
use rancor_core::color::{rgb, Color};
use rancor_core::listing::Kind;
use rancor_core::{rect, Rect};

fn style(size: f32, weight: u16, color: Color) -> TextStyle {
    TextStyle { size, weight, align: Align::Center, color, wrap: false }
}

/// A blue folder, with a mark pressed into its front. `k`: how much of it there is to see.
pub fn folder(p: &Painter, a: Rect, mark: Option<char>, k: f32) {
    let part = |x: f32, y: f32, w: f32, h: f32| rect(a.x + a.w * x, a.y + a.h * y, a.w * w, a.h * h);
    let c = |v: u32| rgb(v).alpha(k);
    let q = a.w * 0.075;
    // The back with its tab, and a sheet that looks out.
    p.fill_gradient(part(0.04, 0.12, 0.40, 0.3), q * 0.9, &[(0.0, c(0x4aa9ec)), (1.0, c(0x2b86cf))], false);
    p.fill_gradient(part(0.04, 0.19, 0.92, 0.5), q, &[(0.0, c(0x3f9fe4)), (1.0, c(0x2b86cf))], false);
    if a.w > 30.0 {
        p.fill(part(0.10, 0.235, 0.80, 0.3), q * 0.5, Color::WHITE.alpha(0.55 * k));
    }
    let front = part(0.04, 0.28, 0.92, 0.60);
    p.fill(front.offset(0.0, a.w * 0.012), q, Color::BLACK.alpha(0.10 * k));
    p.fill_gradient(front, q, &[(0.0, c(0x8fd3fd)), (0.5, c(0x62bbf7)), (1.0, c(0x44a4ee))], false);
    if a.w > 30.0 {
        p.stroke_gradient(front.inset(0.5, 0.5), q, 1.0, &[(0.0, Color::WHITE.alpha(0.7 * k)), (0.35, Color::WHITE.alpha(0.12 * k)), (1.0, Color::WHITE.alpha(0.05 * k))], false);
    }
    if let Some(m) = mark.filter(|_| a.w > 26.0) {
        let r = front.center(a.w * 0.4, a.w * 0.4);
        // Light below and shade in it: pressed into the front.
        p.icon(m, r.offset(0.0, 1.0), a.w * 0.27, Color::WHITE.alpha(0.35 * k));
        p.icon(m, r, a.w * 0.27, c(0x2a7fc4));
    }
}

/// The picture of the app itself: a white folder on a blue tile, filling the whole square.
pub fn app(p: &Painter, a: Rect) {
    let part = |x: f32, y: f32, w: f32, h: f32| rect(a.x + a.w * x, a.y + a.h * y, a.w * w, a.h * h);
    let round = a.w * rancor_platform::tile::ROUND;
    let white = |k: f32| Color::WHITE.alpha(k);
    p.fill_gradient(a, round, &[(0.0, rgb(0x62d0ff)), (0.55, rgb(0x2196f8)), (1.0, rgb(0x0a63e6))], false);
    if a.w > 40.0 {
        p.stroke_gradient(a.inset(0.5, 0.5), round, a.w * 0.006, &[(0.0, white(0.75)), (0.4, white(0.1)), (1.0, white(0.28))], true);
    }
    let q = a.w * 0.055;
    p.fill(part(0.17, 0.25, 0.30, 0.25), q, rgb(0xb9dffd));
    p.fill(part(0.17, 0.31, 0.66, 0.34), q, rgb(0xb9dffd));
    let front = part(0.17, 0.385, 0.66, 0.375);
    if a.w > 40.0 {
        p.fill(front.offset(0.0, -a.w * 0.012), q, rgb(0x0a4fb8).alpha(0.22));
    }
    p.fill_gradient(front, q, &[(0.0, white(1.0)), (1.0, rgb(0xdcefff))], false);
}

/// What stands on a sheet, and in which colour.
pub fn ink(kind: Kind) -> Color {
    rgb(match kind {
        Kind::Image => 0x34a853,
        Kind::Video => 0x8b5cf6,
        Kind::Audio => 0xfb3f6b,
        Kind::Pdf => 0xe5372b,
        Kind::Document | Kind::Markdown => 0x2f7de1,
        Kind::Sheet => 0x1f9d55,
        Kind::Slides => 0xe8662d,
        Kind::Code => 0x5865d6,
        Kind::Archive => 0xb7791f,
        _ => 0x8a8a90,
    })
}
/// A sheet of paper with a folded corner that says what kind of file it is.
pub fn sheet(p: &Painter, a: Rect, kind: Kind, ext: &str, k: f32) {
    let w = a.w * 0.76;
    let r = a.center(w, a.h * 0.96);
    let q = a.w * 0.06;
    let fold = w * 0.27;
    let paper = [(0.0, Color::WHITE.alpha(k)), (1.0, rgb(0xe9eaee).alpha(k))];
    let corners = [(r.x, r.y), (r.right() - fold, r.y), (r.right(), r.y + fold), (r.right(), r.bottom()), (r.x, r.bottom())];
    p.shape(&corners.map(|c| (c.0, c.1 + a.w * 0.012)), q, &[(0.0, Color::BLACK.alpha(0.12 * k)), (1.0, Color::BLACK.alpha(0.12 * k))], (0.0, Color::BLACK));
    p.shape(&corners, q, &paper, (0.7, Color::BLACK.alpha(0.16 * k)));
    let (x, y) = (r.right() - fold, r.y);
    p.shape(&[(x, y), (x + fold, y + fold), (x, y + fold)], q * 0.5, &[(0.0, rgb(0xd5d7de).alpha(k)), (1.0, rgb(0xf7f7f9).alpha(k))], (0.6, Color::BLACK.alpha(0.12 * k)));
    let ink = ink(kind).alpha(k);
    if a.w < 30.0 {
        let line = |i: f32, w: f32| p.fill(rect(r.x + r.w * 0.2, r.y + r.h * (0.42 + i * 0.16), r.w * w, (a.h * 0.055).max(1.0)), 1.0, ink);
        line(0.0, 0.6);
        line(1.0, 0.6);
        line(2.0, 0.36);
        return;
    }
    let glyph = match kind {
        Kind::Code => '\u{E943}',
        Kind::Archive => '\u{F012}',
        Kind::Audio => '\u{E8D6}',
        Kind::Video => '\u{E714}',
        Kind::Image => '\u{E8B9}',
        Kind::Sheet => '\u{E80A}',
        Kind::Font => '\u{E8D2}',
        Kind::Disk => '\u{E958}',
        Kind::App => '\u{E756}',
        _ => '\u{E8E4}',
    };
    p.icon(glyph, rect(r.x, r.y + r.h * 0.28, r.w, r.h * 0.34), a.w * 0.27, ink.alpha(0.9 * k));
    let label = ext.to_uppercase();
    if !label.is_empty() && label.chars().count() <= 6 {
        let size = (a.w * 0.135).max(7.0);
        p.text(&label, rect(r.x, r.bottom() - r.h * 0.27, r.w, r.h * 0.2), style(size, 700, rgb(0x6c6c73).alpha(k)));
    }
}

/// A disk, seen from the front.
pub fn disk(p: &Painter, a: Rect, k: f32) {
    let r = a.center(a.w * 0.9, a.h * 0.52);
    let q = a.w * 0.09;
    p.fill_gradient(r, q, &[(0.0, rgb(0xf4f5f7).alpha(k)), (0.7, rgb(0xc4c7ce).alpha(k)), (1.0, rgb(0xa9adb6).alpha(k))], false);
    p.stroke_gradient(r.inset(0.5, 0.5), q, 1.0, &[(0.0, Color::WHITE.alpha(0.9 * k)), (1.0, Color::BLACK.alpha(0.12 * k))], false);
    p.circle(r.right() - r.h * 0.26, r.bottom() - r.h * 0.26, (a.w * 0.03).max(1.0), rgb(0x34c759).alpha(k));
}
