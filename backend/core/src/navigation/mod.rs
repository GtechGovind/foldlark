//! History, visited folders, pins, tabs, panes and the saved session.
//!
//! A window has [`Tabs`]. Each tab has one to four [`Panes`]. Each pane has its own [`History`].

mod address;
mod history;
mod panes;
mod remote;
mod saved;
mod tabs;
mod tree;
mod typed;
mod visited;

pub use address::{AddressPart, address_parts, nearest_folder, server_name, typed_path};
pub use history::{History, Place, Tool, Visit};
pub use panes::{Moves, PaneError, Panes, Side};
pub use remote::{from_name, is_remote, is_server_name, remote_path, split_remote, to_name};
pub use saved::{ClosedTab, SavedPane, SavedSession, SavedTab, SavedWindow};
pub(crate) use saved::{maybe_path, those_we_know};
pub use tabs::{Tab, TabId, Tabs};
pub use tree::{Branch, BranchState, Tree};
pub use typed::{List, Typed, is_linux, read_typed, with_values};
pub use visited::{fits, pieces, rank_visited};
