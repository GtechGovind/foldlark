//! What a file has that lists do not show: other names, hidden streams and its checksum.

use std::{
    io::{self, Read},
    path::PathBuf,
};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    operations::checksums::HashKind,
};
use backend_system::{
    folders::{names, streams},
    media::{all_properties, open_shared, read_properties},
    operations::hash_file,
};

pub use backend_system::{folders::Stream, media::Property};

use crate::Running;

/// So much of a stream is shown.
const MOST_TEXT: u64 = 64 << 10;

/// Looks closely at files. Nothing is changed.
#[derive(Clone, Copy)]
pub struct Inspect;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hood {
    pub streams: Vec<Stream>,
    /// The other places of the same file.
    pub names: Vec<ItemPath>,
}

impl Inspect {
    /// Lists what belongs to `item`. Sends one answer, or the reason why not.
    pub fn open(&self, item: ItemPath) -> io::Result<Running<Result<Hood, &'static str>>> {
        let job = Job::start(events::INSPECT_OPEN);
        Running::start("inspect", move |events, _| {
            let hood = streams(&item).map(|streams| {
                // Folders have one name, and some drives cannot say.
                let mut names = names(&item).unwrap_or_default();
                names.retain(|name| !name.as_os_str().eq_ignore_ascii_case(item.as_os_str()));
                Hood { streams, names }
            });
            match &hood {
                Ok(hood) => job.done(Some((hood.streams.len() + hood.names.len()) as u64)),
                Err(error) => job.failed(error.code()),
            }
            events.send(hood.map_err(|error| error.code()));
        })
    }

    /// The start of a stream as text. `None` when it is no text.
    pub fn read(&self, stream: PathBuf) -> io::Result<Running<Result<Option<String>, &'static str>>> {
        Running::start("stream", move |events, _| {
            let mut bytes = Vec::new();
            let read = open_shared(&stream)
                .map_err(|_| "failed")
                .and_then(|file| file.take(MOST_TEXT).read_to_end(&mut bytes).map_err(|_| "failed"));
            events.send(read.map(|_| text(&bytes)));
        })
    }

    /// Works out the checksums one after the other and sends each with its number. Files that are only in
    /// the cloud get a reason and stay there. Dropping the job stops it.
    pub fn checksums(
        &self,
        files: Vec<(usize, ItemPath)>,
    ) -> io::Result<Running<(usize, Result<String, &'static str>)>> {
        Running::start("checksums", move |events, cancel| {
            for (number, file) in files {
                let sum = hash_file(&file, &[HashKind::Sha256], &mut |_| !cancel.is_stopped());
                let sum = sum.map(|mut sums| sums.remove(0));
                if cancel.is_stopped() || !events.send((number, sum.map_err(|error| error.code()))) {
                    return;
                }
            }
        })
    }

    /// Every detail that Windows can show in a column. Sends one list, or a reason.
    pub fn properties(&self) -> io::Result<Running<Result<Vec<Property>, &'static str>>> {
        Running::start("properties of windows", |events, _| {
            events.send(all_properties().map_err(|error| error.code()));
        })
    }

    /// Reads the details called `names` and sends the texts of each file with its number. Dropping the job stops it.
    pub fn details(
        &self,
        files: Vec<(usize, ItemPath)>,
        names: Vec<String>,
    ) -> io::Result<Running<(usize, Vec<String>)>> {
        Running::start("columns", move |events, cancel| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            // When Windows cannot be asked at all, the columns stay empty.
            let _ =
                read_properties(&files, &names, |number, texts| !cancel.is_stopped() && events.send((number, texts)));
        })
    }
}

fn text(bytes: &[u8]) -> Option<String> {
    let text = if let Some(wide) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = wide.as_chunks().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    (!text.contains('\0')).then_some(text)
}

#[cfg(test)]
#[path = "../tests/unit/inspect.rs"]
mod tests;
