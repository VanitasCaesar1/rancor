//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod ask;
pub mod calc;
pub mod codes;
pub mod colouring;
pub mod config;
pub mod date;
pub mod desk;
pub mod dock;
pub mod edit;
pub mod emoji;
pub mod feeds;
pub mod gesture;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod listing;
pub mod lyrics;
pub mod markdown;
pub mod marks;
pub mod menubar;
pub mod mission;
pub mod phone;
pub mod qr;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod share;
pub mod snap;
pub mod stash;
pub mod store;
pub mod sun;
pub mod tags;
pub mod tasks;
pub mod tiling;
pub mod toast;
pub mod typing;
pub mod usage;

pub use rancor_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Rancor";
