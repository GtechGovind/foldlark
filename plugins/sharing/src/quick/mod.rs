//! Quick Share, which every Android phone with Google's services has. Phones on the same Wi-Fi find each other
//! by mDNS and send over TCP.
//!
//! Written from Google's own open sources: google/nearby, google/ukey2 and google/securemessage, all under the
//! Apache License 2.0. Each file names the part it follows.

mod channel;
mod handshake;
mod name;
mod offline;
mod proto;
mod receive;
mod seal;
mod send;
mod sharing;
mod wire;

pub use name::{Me, SERVICE, clean, describe, id};
pub use receive::listen;
pub use send::send;

#[cfg(test)]
#[path = "../../tests/unit/quick/mod.rs"]
mod tests;
