//! Which apps keep files busy, and how to make them let go.

use std::{io, thread, time::Duration};

use backend_core::{
    items::ItemPath,
    logs::{self, events},
};
use backend_system::security::{self, holders};

use super::Operations;
use crate::Running;

pub use security::Holder;

/// How often it is asked whether files are free again.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// What the user wants an app to do that has a file open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetGo {
    /// Ask its window to close. It may ask the user to save first.
    Close,
    /// End it at once. What it had not saved is lost.
    End,
}

impl Operations {
    /// Sends the apps that hold any of `files`, and again when that changes. Ends when nobody holds them any more.
    pub fn holders(&self, files: Vec<ItemPath>) -> io::Result<Running<Vec<Holder>>> {
        Running::start("holders", move |events, cancel| {
            let job = logs::Job::start(events::LOCK_FIND);
            let mut last = match holders(&files) {
                Ok(found) => {
                    job.done(Some(found.len() as u64));
                    found
                }
                Err(reason) => return job.failed(reason.code()),
            };
            while events.send(last.clone()) && !last.is_empty() {
                // Only the first look is worth a log line.
                last = loop {
                    thread::sleep(LOOK_AGAIN);
                    if cancel.is_stopped() {
                        return;
                    }
                    match holders(&files) {
                        Ok(now) if now != last => break now,
                        Ok(_) => {}
                        Err(_) => return,
                    }
                };
            }
        })
    }

    /// Asks an app to let go. Sends an error code when that failed.
    pub fn let_go(&self, holder: Holder, how: LetGo) -> io::Result<Running<&'static str>> {
        Running::start("let go", move |events, _| {
            let done = match how {
                LetGo::Close => security::close(&holder),
                LetGo::End => security::end(&holder),
            };
            if let Err(reason) = done {
                events.send(reason.code());
            }
        })
    }
}
