//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod agents;
pub mod apps;
pub mod arrange;
pub mod audio;
pub mod camera;
pub mod clipboard;
pub mod defaults;
pub mod desk;
pub mod desks;
pub mod dialogs;
pub mod dock;
pub mod dress;
pub mod files;
pub mod folder;
pub mod frames;
pub mod helper;
pub mod image;
pub mod keys;
pub mod lights;
pub mod media;
pub mod menus;
pub mod net;
pub mod notify;
pub mod offers;
pub mod pad;
pub mod pdf;
pub mod phone;
pub mod power;
pub mod privacy;
pub mod procs;
pub mod saver;
pub mod share;
pub mod snap;
pub mod sqlite;
pub mod stats;
pub mod system;
pub mod taskbar;
pub mod tidy;
pub mod tile;
pub mod tray;
pub mod util;
pub mod wallpaper;
pub mod web;
pub mod wheel;
pub mod wins;
pub mod zone;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};

/// Everything of Windows that was changed for as long as we run is as before. Safe to call at any time.
pub fn restore() {
    taskbar::restore();
    arrange::restore();
    frames::restore();
    pad::restore();
    desk::restore();
    defaults::folders_back();
    saver::restore();
}
