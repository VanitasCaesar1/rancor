//! The drawing side of the shell. Containers live in the system compositor, which animates
//! them on its own; what is inside them is painted with Direct2D only when it changes.
pub mod effect;
pub mod gfx;
pub mod glass;
pub mod painter;
pub mod parts;
pub mod play;
pub mod stage;
pub mod thumbs;

pub use gfx::{Gfx, Layer};
pub use glass::{edge, Backdrop, Coat, Glass, GlassStyle, Shape};
pub use painter::{Align, Bitmap, Painter, Run, TextStyle, EMOJI};
pub use stage::{Actor, Stage};
pub use thumbs::{Shot, Thumbs};
