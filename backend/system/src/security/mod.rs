//! Who may use a file, where it came from, and whether it can be trusted.

mod origin;
mod permissions;
mod scan;
mod signature;

pub use origin::{Origin, origin};
pub(crate) use origin::{mark, set_mark};
pub use permissions::{Access, Level, Right, access};
pub use scan::{ScanError, Verdict, scan};
pub use signature::{Signature, signature};
