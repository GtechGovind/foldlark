//! Shares files with devices near by that have no app of ours. `main.rs` answers the app with this.

pub mod crypto;
pub mod desk;
pub mod files;
pub mod nearby;
pub mod network;
pub mod page;
pub mod quick;

#[cfg(test)]
#[path = "../tests/unit/test_place.rs"]
mod test_place;
