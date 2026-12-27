//! Lists and watches folders, and handles long and odd paths.
//!
//! Only the folder asked for is read. Links inside it are rows like any other and are never followed.

mod error;
mod held;
mod joined;
mod list;
mod listener;
mod notice;
mod path;
mod places;
mod records;
mod seen;
#[cfg(test)]
#[path = "../../tests/unit/folders/test_folder.rs"]
pub(crate) mod test_folder;
mod watch;

pub use error::FolderError;
pub use held::{For, Held, is_link_error};
pub use list::list_folder;
pub use notice::{Notice, Woken};
pub use path::long_path;
pub(crate) use places::known_folder;
pub use places::{admin_folder, places_of_windows};
pub use seen::Listed;
pub use watch::{Change, FolderWatch, Update};
