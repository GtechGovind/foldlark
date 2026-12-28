//! History, visited folders, pins, tabs, panes and the saved session.
//!
//! A window has [`Tabs`]. Each tab has one to four [`Panes`]. Each pane has its own [`History`].

mod address;
mod history;
mod panes;
mod saved;
mod tabs;
mod tree;
mod typed;
mod visited;

pub use address::{AddressPart, address_parts, nearest_folder, typed_path};
pub use history::{History, Place, Visit};
pub use panes::{Moves, PaneError, Panes, Side};
pub(crate) use saved::those_we_know;
pub use saved::{ClosedTab, SavedPane, SavedSession, SavedTab, SavedWindow};
pub use tabs::{Tab, TabId, Tabs};
pub use tree::{Branch, BranchState, Tree};
pub use typed::{List, Terminal, Typed, is_linux, read_typed, with_values};
pub use visited::{fits, pieces, rank_visited};
