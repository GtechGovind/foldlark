//! History, visited folders, pins, tabs, panes and the saved session.
//!
//! A window has [`Tabs`]. Each tab has one or two [`Panes`]. Each pane has its own [`History`].

mod address;
mod history;
mod panes;
mod remote;
mod tabs;

pub use address::{AddressPart, address_parts, nearest_folder, server_name, typed_path};
pub use history::{History, Place, Tool, Visit};
pub use panes::{PaneError, Panes, Side};
pub use remote::{from_name, is_remote, is_server_name, remote_path, split_remote, to_name};
pub use tabs::{Tab, TabId, Tabs};
