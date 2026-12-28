//! What Windows does in the network: PCs, their shared folders, and sharing with devices near by.

mod shares;
mod sheet;
mod windows_sharing;

pub use shares::{mapped_computers, shares_of};
pub use sheet::{Shareable, show_sheet};
pub use windows_sharing::{Receiving, receiving};
