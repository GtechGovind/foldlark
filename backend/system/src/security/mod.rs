//! Who may use a file, and who is using it now.

mod holders;

pub use holders::{Holder, close, end, holders};

pub mod hash;
mod origin;
mod permissions;
mod scan;
mod signature;
pub mod update;

pub use origin::{Origin, mark_as_foreign, origin};
pub(crate) use origin::{mark, set_mark};
pub use permissions::{Access, Level, Right, access};
pub use scan::{ScanError, Verdict, scan};
pub use signature::{Signature, signature};

mod process;
mod rights;

pub use process::{allow_all_files, allow_seeing_programs, only_windows_libraries};
pub use rights::{belongs_to_installer, given_to, rights, set_rights};

pub mod secrets;
