//! Lists and watches folders, and handles long and odd paths.
//!
//! Only the folder asked for is read. Links inside it are rows like any other and are never followed.

mod about;
mod appearance;
mod colored;
mod entries;
mod error;
mod far;
mod held;
mod identity;
mod joined;
mod library;
mod link;
mod list;
mod listener;
mod notice;
mod path;
mod places;
mod records;
mod seen;
mod streams;
mod sum;
#[cfg(test)]
#[path = "../../tests/unit/folders/test_folder.rs"]
pub(crate) mod test_folder;
mod watch;
mod windows_places;

pub use about::{About, LinkKind, about};
pub(crate) use about::{attribute, set_attribute, set_compressed, set_encrypted};
pub use appearance::own_icon;
pub(crate) use appearance::{folder_icon, set_folder_icon};
pub use colored::{Rgb, colored_folder, colored_folder_file};
pub use entries::{RawEntry, read_entries};
pub use error::FolderError;
pub use held::{For, Held, is_link_error};
pub use identity::{Known, Whereabouts, find_by_identity, identify};
pub(crate) use library::{library_folders, set_library_folders};
pub use link::link_target;
pub(crate) use link::shortcut_target;
pub use list::{is_only_in_cloud, list_folder, list_one_of_many, read_item};
pub use notice::{Notice, Woken};
pub use path::{expand, hide, long_names, long_path};
pub(crate) use places::known_folder;
pub use places::{admin_folder, places_of_windows};
pub use seen::Listed;
pub use streams::{Stream, names, streams};
pub use sum::{Found, Sum, sum_up, sum_up_and_see};
pub use watch::{Change, FolderWatch, Update};
pub use windows_places::{PlaceItem, list_place};
