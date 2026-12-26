//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod agents;
pub mod apps;
pub mod audio;
pub mod clipboard;
pub mod desks;
pub mod dialogs;
pub mod dock;
pub mod files;
pub mod folder;
pub mod image;
pub mod keys;
pub mod media;
pub mod menus;
pub mod net;
pub mod notify;
pub mod pdf;
pub mod power;
pub mod privacy;
pub mod snap;
pub mod sqlite;
pub mod stats;
pub mod system;
pub mod taskbar;
pub mod tile;
pub mod tray;
pub mod util;
pub mod wallpaper;
pub mod web;
pub mod wins;
pub mod zone;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};
