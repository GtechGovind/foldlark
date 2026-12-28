//! Thumbnails, icons, pictures and file contents for preview.
//!
//! Files are opened so that others can still change, move or delete them. A file that is only in
//! the cloud is never read, because that would download it.

mod bitmap;
mod cache;
mod com;
mod convert;
mod details;
mod error;
mod facts;
mod file;
mod icons;
mod picture;
mod properties;
#[cfg(test)]
#[path = "../../tests/unit/media/samples.rs"]
mod samples;
mod shared;
mod sound;
mod taken;
#[cfg(test)]
#[path = "../../tests/unit/media.rs"]
mod tests;
mod thumbnails;
mod words;

pub(crate) use bitmap::png_of_bitmap;
pub use cache::ThumbnailCache;
pub(crate) use com::use_com;
pub use convert::convert_picture;
pub(crate) use details::write_details;
pub use details::{Detail, read_details};
pub use error::MediaError;
pub use facts::{PictureFacts, photo_facts, picture_facts};
pub(crate) use file::is_only_in_cloud;
pub use file::{PreviewFile, open_shared};
pub(crate) use icons::prepare_icons;
pub use icons::{IconOf, load_icon, load_icon_in};
pub(crate) use picture::from_shell_bitmap;
pub use picture::{Pixels, from_icon, load_far_picture, load_picture};
pub use properties::{Property, all_properties, read_properties};
pub use shared::SharedMemory;
pub use sound::Speaker;
pub use taken::{TakenBy, clock_at, photo_taken, taken_by_start, taken_by_windows, time_of};
pub use thumbnails::{Thumbnail, Wanted, load_thumbnails, save_thumbnail, saved_thumbnail};
pub use words::{PictureText, picture_text};
