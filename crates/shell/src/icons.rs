//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use rancor_platform::image::Pixels;
use rancor_platform::{apps, image};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// Things in a folder of the dock.
pub const SHELF: &str = "shelf:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// Icons on the tile of the dock: `tile:`, two letters for the look, and the key of the icon itself.
pub const TILE: &str = "tile:";
/// Pixels of such a tile.
pub static TILE_SIZE: AtomicI32 = AtomicI32::new(112);

/// Apps of the phone: `phone:` and the name Apple knows them by. Only if the user wants them from there.
pub static STORE: AtomicBool = AtomicBool::new(false);

/// Slow; runs on a worker thread.
pub fn load(key: &str) -> Option<Pixels> {
    if let Some((look, k)) = key.strip_prefix(TILE).and_then(|k| k.split_once(':')) {
        let px = TILE_SIZE.load(Relaxed);
        let own = if k.contains(":\\") { image::load(k, px as u32).ok() } else { None };
        let p = own.or_else(|| apps::icon(k, px)).or_else(|| apps::sender_icon(k))?;
        return Some(rancor_platform::tile::tile(&p, px as u32, rancor_platform::tile::Look { clear: look.starts_with('c'), dark: look.ends_with('d') }));
    }
    if let Some(b) = key.strip_prefix(crate::phone::APP) {
        return if STORE.load(Relaxed) { crate::phone::store_icon(b) } else { None };
    }
    if key == "folder:" {
        return apps::icon(&std::env::var("SystemRoot").unwrap_or_default(), 128);
    }
    if let Some(p) = key.strip_prefix(SHELF) {
        // Small icons of programs would come in a white frame.
        let program = ["exe", "msi", "lnk"].contains(&rancor_core::listing::extension(p).as_str());
        return if program { apps::icon(p, 112) } else { None }.or_else(|| apps::preview(p, 112));
    }
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    apps::icon(key, SIZE.load(Relaxed)).or_else(|| apps::sender_icon(key))
}
