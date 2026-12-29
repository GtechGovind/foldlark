//! Quick Share, which every Android phone with Google's services has. Phones on the same Wi-Fi find each other
//! by mDNS and send over TCP.
//!
//! Two PCs with this app speak the same, and add a little: they can know each other again (`known.rs`), and go on with
//! a file after a break. That is in fields of their own, which others never get to see.
//!
//! Written from Google's own open sources: google/nearby, google/ukey2 and google/securemessage, all under the
//! Apache License 2.0. Each file names the part it follows.

mod channel;
mod handshake;
mod known;
mod name;
mod offline;
mod proto;
mod receive;
mod seal;
mod send;
mod sharing;
mod wire;

pub use known::{TAGS, recognise, tags};
pub use name::{Me, SERVICE, clean, describe, id};
pub use receive::{Host, listen};
pub use send::{Order, Peer, send};

#[cfg(test)]
#[path = "../../tests/unit/quick/mod.rs"]
mod tests;
