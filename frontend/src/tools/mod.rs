//! Tools for more than one file at once, and those that look at files closely.

mod archive;
pub mod properties;
pub mod scan;
pub mod versions;

pub use archive::make_archive;
