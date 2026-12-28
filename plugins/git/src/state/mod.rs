//! Compares the disk with what Git knows.

mod contents;
mod known;
mod look;
mod staged;

pub use contents::Reader;
pub use known::{Kind, Known};
pub use look::{Folder, Listed, Look, list};
pub use staged::Committed;
