//! The one door between the window and everything else.
//!
//! Each area has its own file that adds methods to [`Engine`]. A method returns at
//! once with a [`Running`] job, and results arrive through its events.

mod running;

pub use running::{Cancel, Events, Running};

/// Starts work for the window. Cheap to clone.
#[derive(Clone, Default)]
pub struct Engine {}
