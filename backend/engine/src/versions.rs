//! Older copies of files and folders that Windows kept.

use std::io;

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
};
use backend_system::drives::versions;

pub use backend_system::drives::Version;

use crate::Running;

/// Finds older copies. They are only read, and brought back with [`crate::operations::Task::Again`].
#[derive(Clone, Copy)]
pub struct Versions;

impl Versions {
    /// Sends one list, the newest copy first, or the reason why there is none. Dropping the job stops it.
    pub fn list(&self, item: ItemPath) -> io::Result<Running<Result<Vec<Version>, &'static str>>> {
        let job = Job::start(events::VERSIONS_LIST);
        Running::start("versions", move |events, cancel| {
            let found = versions(&item, &|| cancel.is_stopped()).map_err(|error| error.code());
            match &found {
                _ if cancel.is_stopped() => job.failed("cancelled"),
                Ok(all) => job.done(Some(all.len() as u64)),
                Err(code) => job.failed(code),
            }
            events.send(found);
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/versions.rs"]
mod tests;
