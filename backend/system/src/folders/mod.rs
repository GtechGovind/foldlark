//! Lists and watches folders, and handles long and odd paths.
//!
//! Only the folder asked for is read. Links inside it are rows like any other and are never followed.

mod about;
mod appearance;
mod error;
mod joined;
mod library;
mod list;
mod listener;
mod notice;
mod path;
mod records;
#[cfg(test)]
#[path = "../../tests/unit/folders/test_folder.rs"]
pub(crate) mod test_folder;
mod watch;

pub use about::{About, LinkKind, about};
pub(crate) use about::{attribute, set_attribute, set_compressed, set_encrypted};
pub(crate) use appearance::{folder_icon, set_folder_icon};
pub use error::FolderError;
pub(crate) use library::{library_folders, set_library_folders};
pub use list::list_folder;
pub use notice::{Notice, Woken};
pub use path::long_path;
pub use watch::{Change, FolderWatch, Update};
