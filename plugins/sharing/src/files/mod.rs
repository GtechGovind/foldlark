//! Files on their way out and in. Both ways of sharing use these.

mod crc;
mod kept;
mod outgoing;
mod received;
mod zip;
mod zip_format;

pub use kept::{Earlier, Kept, Token};
pub use outgoing::{Outgoing, all_in_one, look, total};
pub use received::{Unfinished, has_room};

/// A short fixed reason why something did not work. The app has words for each.
pub type Code = &'static str;
