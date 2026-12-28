//! Network places and the folders of cloud services.

mod cloud_files;
mod cloud_roots;
mod connect;
mod share;

pub use cloud_files::{CloudState, Keep, cloud_states, is_cloud_folder, keep};
pub use cloud_roots::{CloudRoot, cloud_roots, watch_cloud_roots};
pub use connect::{ConnectError, disconnect, map_drive, sign_in};
pub use share::is_far;
pub(crate) use share::shares;
