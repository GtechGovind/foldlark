//! Who may use a file, where it came from, and whether it can be trusted.

mod origin;
mod scan;

pub use origin::{Origin, origin};
pub(crate) use origin::{mark, set_mark};
pub use scan::{ScanError, Verdict, scan};
