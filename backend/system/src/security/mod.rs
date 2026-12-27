//! Who may use a file, where it came from, and whether it can be trusted.

mod origin;

pub use origin::{Origin, origin};
pub(crate) use origin::{mark, set_mark};
