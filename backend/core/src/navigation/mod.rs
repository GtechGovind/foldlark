//! History, visited folders, pins, tabs, panes and the saved session.
//!
//! A window has [`Tabs`]. Each tab has one or two [`Panes`]. Each pane has its own [`History`].

mod address;
mod history;
mod panes;
mod tabs;

pub use address::{AddressPart, address_parts, nearest_folder, typed_path};
pub use history::{History, Place, Visit};
pub use panes::{PaneError, Panes, Side};
pub use tabs::{Tab, TabId, Tabs};
