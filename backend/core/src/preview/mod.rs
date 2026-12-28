//! Turns bytes into what a viewer shows.
//!
//! It never opens a file itself: the caller passes a function that reads bytes at a position.

mod encoding;
mod hex;
mod lines;
mod written;

pub use encoding::{Encoding, detect};
pub use hex::{hex_letters, hex_place, hex_row};
pub use lines::{Line, Page, TextFile};
pub use written::line_of;
