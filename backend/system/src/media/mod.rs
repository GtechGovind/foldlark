//! Thumbnails, icons, pictures and file contents for preview.
//!
//! Files are opened so that others can still change, move or delete them. A file that is only in
//! the cloud is never read, because that would download it.

mod cache;
mod com;
mod error;
mod facts;
mod file;
mod icons;
mod picture;
#[cfg(test)]
#[path = "../../tests/unit/media/samples.rs"]
mod samples;
mod sheet;
mod taken;
#[cfg(test)]
#[path = "../../tests/unit/media.rs"]
mod tests;
mod thumbnails;
mod words;

pub use cache::ThumbnailCache;
pub(crate) use com::use_com;
pub use error::MediaError;
pub use facts::{PictureFacts, picture_facts};
pub use file::PreviewFile;
pub(crate) use icons::prepare_icons;
pub use icons::{IconOf, load_icon};
pub(crate) use picture::from_shell_bitmap;
pub use picture::{Pixels, load_far_picture, load_picture};
pub use sheet::read_sheet;
pub use taken::{clock_at, photo_taken, time_of};
pub use thumbnails::{Thumbnail, Wanted, load_thumbnails, saved_thumbnail};
pub use words::{PictureText, picture_text};
