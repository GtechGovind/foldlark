//! Turns bytes into what a viewer shows.
//!
//! It never opens a file itself: the caller passes a function that reads bytes at a position.

mod diff;
mod encoding;
mod json;
mod lines;
mod table;

pub use diff::{Beside, side_by_side};
pub use encoding::{Encoding, detect, read_text, to_text};
pub use json::{JsonLine, JsonValue, read_json, write_json};
pub use lines::{Line, Page, TextFile};
pub use table::Table;
