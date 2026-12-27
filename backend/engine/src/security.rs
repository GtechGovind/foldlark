//! Whether files can be trusted: what the antivirus says about them.

use std::io;

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
};
use backend_system::security::{self, ScanError, Verdict};

use crate::Running;

/// Questions about safety. Nothing is changed by them.
#[derive(Clone, Copy)]
pub struct Security;

/// How a scan goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scan {
    /// The antivirus found something in this one. It is still there.
    Dangerous(ItemPath),
    /// This one could not be looked at.
    Unknown(ItemPath, &'static str),
    /// The last event.
    Done,
    /// Always the last event: no item can be scanned.
    Failed(&'static str),
}

impl Security {
    /// Lets the antivirus look at `items`, with everything inside folders. Dropping the job stops it.
    pub fn scan(&self, items: Vec<ItemPath>) -> io::Result<Running<Scan>> {
        let job = Job::start(events::SECURITY_SCAN);
        Running::start("scan", move |events, cancel| {
            let mut found = 0;
            for item in items {
                let event = match security::scan(&item, &|| cancel.is_stopped()) {
                    Ok(Verdict::Clean) => continue,
                    Ok(Verdict::Dangerous) => {
                        found += 1;
                        Scan::Dangerous(item)
                    }
                    // The next ones would end the same way.
                    Err(error @ (ScanError::Cancelled | ScanError::NoAntivirus)) => {
                        job.failed(error.code());
                        events.send(Scan::Failed(error.code()));
                        return;
                    }
                    Err(error) => Scan::Unknown(item, error.code()),
                };
                events.send(event);
            }
            job.done(Some(found));
            events.send(Scan::Done);
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/security.rs"]
mod tests;
