//! What Windows itself offers for sharing with devices near by.

mod sheet;
mod windows_sharing;

pub use sheet::{Shareable, show_sheet};
pub use windows_sharing::{Receiving, receiving};
