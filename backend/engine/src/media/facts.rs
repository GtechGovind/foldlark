//! The size of a picture and when it was taken.

use std::{io, path::PathBuf};

pub use backend_system::media::PictureFacts;

use super::{Media, is_picture};
use crate::Running;

impl Media {
    /// Sends nothing for a file that is no picture, is broken or is only in the cloud.
    pub fn picture_facts(&self, path: PathBuf) -> io::Result<Running<PictureFacts>> {
        Running::start("picture facts", move |events, _| {
            if is_picture(&path)
                && let Ok(facts) = backend_system::media::picture_facts(&path)
            {
                events.send(facts);
            }
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/media/facts.rs"]
mod tests;
