//! Turns bytes into what a viewer shows.
//!
//! It never opens a file itself: the caller passes a function that reads bytes at a position.

mod diff;
mod encoding;
mod hex;
mod json;
mod lines;
mod table;
mod taken;
mod written;

pub use diff::{Beside, side_by_side};
pub use encoding::{Encoding, detect, read_text, to_text};
pub use hex::{hex_letters, hex_place, hex_row};
pub use json::{JsonLine, JsonValue, read_json, write_json};
pub use lines::{Line, Page, TextFile};
pub use table::Table;
pub use taken::{is_media, taken_in_photo};
pub use written::line_of;
