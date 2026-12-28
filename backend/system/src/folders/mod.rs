//! Lists and watches folders, and handles long and odd paths.
//!
//! Only the folder asked for is read. Links inside it are rows like any other and are never followed.

mod error;
mod joined;
mod list;
mod listener;
mod notice;
mod path;
mod records;
mod sum;
#[cfg(test)]
#[path = "../../tests/unit/folders/test_folder.rs"]
pub(crate) mod test_folder;
mod watch;

pub use error::FolderError;
pub use list::list_folder;
pub use notice::{Notice, Woken};
pub use path::long_path;
pub use sum::{Found, Sum, sum_up, sum_up_and_see};
pub use watch::{Change, FolderWatch, Update};
