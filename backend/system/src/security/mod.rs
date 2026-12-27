//! Who may do what with a file, and who this program works for.

mod process;
mod rights;

pub use process::{allow_all_files, allow_seeing_programs, only_windows_libraries};
pub use rights::{belongs_to_installer, given_to, rights, set_rights};
