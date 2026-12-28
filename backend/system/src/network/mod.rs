//! Network places and the folders of cloud services.

mod cloud_files;
mod cloud_roots;
mod cloud_service;
mod connect;
mod downloads;
mod share;
mod sharing;

pub use cloud_files::{CloudState, Keep, cloud_states, is_cloud_folder, keep};
pub use cloud_roots::{CloudRoot, cloud_roots, watch_cloud_roots};
pub use cloud_service::{CloudService, cloud_service, is_in};
pub use connect::{ConnectError, disconnect, map_drive, sign_in};
pub use downloads::downloads;
pub use share::is_far;
pub(crate) use share::shares;
pub use sharing::share_folder;

mod sheet;
mod windows_sharing;

pub use sheet::{Shareable, show_sheet};
pub use windows_sharing::{Receiving, receiving};
