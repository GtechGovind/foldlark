//! Fingers on the touch screen, for the window they are in.

use std::io;

use async_channel::Receiver;
use backend_system::input::follow_fingers;

pub use backend_system::input::{Does, Finger};

/// What the fingers in one window do, in order.
pub struct Fingers(Receiver<Finger>);

impl Fingers {
    /// `window` is its handle. Call it on the thread of the window. Once this is dropped, Windows makes a mouse of the
    /// fingers again.
    pub fn of(window: isize) -> io::Result<Self> {
        // The window takes them on the same thread that puts them in, so they are never many.
        let (sender, receiver) = async_channel::unbounded();
        follow_fingers(window, move |finger| sender.try_send(finger).is_ok())?;
        Ok(Self(receiver))
    }

    /// `None` when the window is gone.
    pub async fn next(&self) -> Option<Finger> {
        self.0.recv().await.ok()
    }
}
