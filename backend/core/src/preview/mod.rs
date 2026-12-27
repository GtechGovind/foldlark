//! Turns bytes into what a viewer shows.
//!
//! It never opens a file itself: the caller passes a function that reads bytes at a position.

mod encoding;
mod lines;

pub use encoding::{Encoding, detect, to_text};
pub use lines::{Line, Page, TextFile};
