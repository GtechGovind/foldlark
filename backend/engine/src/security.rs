//! Whether files can be trusted: who may use them, who signed them, and what the antivirus says.

use std::{io, path::Path};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
};
use backend_system::{
    operations::OperationError,
    security::{self, ScanError, Verdict},
};

pub use backend_system::security::{Access, Level, Right, Signature};

use crate::Running;

/// Files that Windows checks for a signature.
const SIGNED: [&str; 14] =
    ["exe", "dll", "sys", "msi", "msix", "appx", "cat", "ocx", "cpl", "scr", "ps1", "psm1", "vbs", "js"];

/// Questions about safety. Nothing is changed by them.
#[derive(Clone, Copy)]
pub struct Security;

/// What is known about one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trust {
    pub access: Access,
    /// `None` for a kind of file that is never signed.
    pub signature: Option<Signature>,
}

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
    /// Reads who can do what with `item`, and who signed it. Sends one answer, or the reason why not.
    pub fn read(&self, item: ItemPath) -> io::Result<Running<Result<Trust, &'static str>>> {
        let job = Job::start(events::SECURITY_READ);
        Running::start("security", move |events, _| {
            let access = security::access(&item).map_err(|error: OperationError| error.code());
            match &access {
                Ok(_) => job.done(None),
                Err(code) => job.failed(code),
            }
            let signature = access.is_ok().then(|| signature(&item)).flatten();
            events.send(access.map(|access| Trust { access, signature }));
        })
    }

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

fn signature(item: &Path) -> Option<Signature> {
    let ending = item.extension()?.to_str()?;
    SIGNED.iter().any(|known| known.eq_ignore_ascii_case(ending)).then(|| security::signature(item)).flatten()
}

#[cfg(test)]
#[path = "../tests/unit/security.rs"]
mod tests;
