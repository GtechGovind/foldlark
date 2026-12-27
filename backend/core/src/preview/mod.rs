//! Turns bytes into what a viewer shows.
//!
//! It never opens a file itself: the caller passes a function that reads bytes at a position.

mod diff;
mod encoding;
mod lines;

pub use diff::{Beside, side_by_side};
pub use encoding::{Encoding, detect};
pub use lines::{Line, Page, TextFile};
