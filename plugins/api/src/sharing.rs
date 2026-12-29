//! What the app asks `plugins/sharing`, and what it answers.
//!
//! Names of devices and files come from other devices. They are cleaned and cut by the plugin, but are still
//! only text to show. Codes of what went wrong are short and fixed.

use std::{fmt, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Question {
    /// Until it is stopped: shows this PC to phones and PCs nearby, and receives what the user accepts.
    /// Sends [`Nearby`] as parts.
    Nearby {
        /// Received files are saved here.
        into: PathBuf,
        /// Also looks for devices to send to.
        search: bool,
        /// Devices that are recognised. `None` when this PC remembers nobody and is a stranger to everybody.
        known: Option<Vec<Known>>,
    },
    /// Sends files and folders to a device of [`Nearby::Devices`]. Sends [`Step`] as parts.
    Send {
        device: String,
        /// The known device that the user chose. Nobody else gets anything.
        only: Option<String>,
        items: Vec<PathBuf>,
        known: Option<Vec<Known>>,
    },
    /// Opens a page for one phone: to take `items`, or without any to give files to this PC.
    /// Sends [`Nearby`] as parts.
    Page { items: Vec<PathBuf>, into: PathBuf },
    /// The user's answer to a [`Request`]. A "no" also stops what is being received already.
    Answer { request: u64, accept: bool },
}

/// So many devices can be known, because that many fit into what a PC shows on the network.
pub const MOST_KNOWN: usize = 24;

/// A device the user remembered. Only a PC with this app can be one, and it keeps the other half.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// Made from the key, and says nothing about it.
    pub id: String,
    pub key: Key,
}

/// Whoever has it counts as that device, so it must not show up in a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key(pub String);

impl fmt::Debug for Key {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        to.write_str("Key(..)")
    }
}

/// Whether this PC and another device have met before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Met {
    /// It cannot be remembered, because it has no app of ours.
    Stranger,
    /// Not remembered on both sides. With this the user can do so.
    New(Known),
    /// It has proved to be the known device with this id.
    Known(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Nearby {
    /// Everything that can be reached now. After it, an earlier "no_network" no longer counts.
    Devices(Vec<Device>),
    /// This PC cannot be seen or cannot look for others. The reason is a code. The rest goes on.
    Limited(String),
    /// The page is open at this address, which holds its secret.
    Page(Page),
    /// The phone that scanned the code, such as "iPhone". Nobody else gets in any more.
    Opened { by: String, code: String },
    /// Files of the page are on their way to the phone.
    Giving(Step),
    /// Somebody wants to send something. Nothing is saved before [`Question::Answer`].
    Request(Request),
    /// How a request goes on.
    Receiving { request: u64, step: Step },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The id of the known device that it says it is. It has to prove that before anything is sent.
    pub known: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Phone,
    Tablet,
    Computer,
    /// Reached only through Windows' own sharing.
    Windows,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub address: String,
    /// The rows of the QR code, from the top. True is dark.
    pub picture: Vec<Vec<bool>>,
    /// Seconds until the page closes.
    pub open_for: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub from: String,
    pub kind: Kind,
    /// The other screen shows the same one.
    pub code: String,
    pub met: Met,
    /// The first ones.
    pub names: Vec<String>,
    pub count: u64,
    pub bytes: u64,
}

/// One moment of a transfer. After an ending nothing follows, but a phone may take a file of a page again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// The other side has to say yes. Its screen shows the same code.
    Waiting {
        code: String,
        met: Met,
    },
    Moving {
        done: u64,
        total: u64,
    },
    /// With the first saved file, for the one who received.
    Done {
        files: u64,
        first: Option<PathBuf>,
    },
    /// The reason is a code. What arrived whole before it stays. The rest is removed, except
    /// with "can_go_on": then the same files go on from there when they are sent again.
    Failed(String),
}
