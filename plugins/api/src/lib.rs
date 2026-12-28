//! How the app and its plugins talk. The app's side is [`Plugin`], the plugin's side is [`serve`].

mod admin;
pub mod archives;
pub mod dialogs;
pub mod extensions;
pub mod git;
mod host;
mod locked;
pub mod remote;
mod serve;
pub mod sharing;
pub mod shell;
pub mod updates;
pub mod viewer;

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

pub use admin::{AdminHelper, AdminProgress, App, do_one_job};
pub use host::{Plugin, PluginError};
pub use locked::Lock;
pub use serve::{Reply, serve, serve_as};

/// Changes when an older plugin would not understand the app any more, or the other way round.
const VERSION: u32 = 2;
const MAX_MESSAGE: u32 = 16 * 1024 * 1024;

/// What the one who asked wants a running answer to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    GoOn,
    /// Stand still, and go on later from here.
    Rest,
    Stop,
}

impl Wish {
    /// For work that only ever goes on or stops.
    pub fn stop_if(is_stopped: bool) -> Self {
        if is_stopped { Self::Stop } else { Self::GoOn }
    }
}

/// How far long work is. Items count everything inside folders too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub items_done: u64,
    pub items_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Serialize, Deserialize)]
enum ToPlugin {
    Ask { id: u64, body: Value },
    Rest { id: u64, rests: bool },
    Cancel { id: u64 },
}

#[derive(Serialize, Deserialize)]
enum FromPlugin {
    /// Always the first message.
    Hello {
        version: u32,
    },
    /// Some of the answer. More follows.
    Part {
        id: u64,
        body: Value,
    },
    Done {
        id: u64,
        body: Value,
    },
    Failed {
        id: u64,
        code: String,
    },
    /// Nothing to do for a while, so the plugin closes. What was asked at the same moment was not begun.
    Bye,
}

fn write_message(to: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut bytes = vec![0; size_of::<u32>()];
    serde_json::to_writer(&mut bytes, message)?;
    let size = u32::try_from(bytes.len() - size_of::<u32>()).unwrap_or(u32::MAX);
    if size > MAX_MESSAGE {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    bytes[..size_of::<u32>()].copy_from_slice(&size.to_le_bytes());
    to.write_all(&bytes)?;
    to.flush()
}

/// Waits for the next message. An error also when the other side is gone.
fn read_message<T: DeserializeOwned>(from: &mut impl Read) -> io::Result<T> {
    let mut size = [0; size_of::<u32>()];
    from.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size);
    if size > MAX_MESSAGE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Grows with what really arrives, because the size is only a claim.
    let mut bytes = Vec::new();
    if from.take(size.into()).read_to_end(&mut bytes)? < size as usize {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
