//! PCs in the network, their shared folders, and the Linux systems on this PC.

mod linux;
mod shares;

pub use linux::{linux_path, linux_systems};
pub use shares::{mapped_computers, shares_of};
