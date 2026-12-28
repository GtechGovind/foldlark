//! Lists and watches folders, and handles long and odd paths.
//!
//! Only the folder asked for is read. Links inside it are rows like any other and are never followed.

mod error;
mod joined;
mod link;
mod list;
mod listener;
mod notice;
mod path;
mod records;
#[cfg(test)]
#[path = "../../tests/unit/folders/test_folder.rs"]
pub(crate) mod test_folder;
mod watch;

pub use error::FolderError;
pub use link::link_target;
pub(crate) use link::shortcut_target;
pub use list::{list_folder, list_one_of_many};
pub use notice::{Notice, Woken};
pub use path::long_path;
pub use watch::{Change, FolderWatch, Update};
