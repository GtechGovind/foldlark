//! Keeps the PC from going to sleep in the middle of work.

use std::marker::PhantomData;

use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

/// While this lives the PC does not go to sleep by itself. The screen may still turn off.
///
/// Windows forgets it with the thread, so a killed app keeps no PC awake.
pub struct Awake {
    /// Only the thread that asked can take it back.
    _same_thread: PhantomData<*const ()>,
}

impl Awake {
    /// Asks Windows to stay awake for the work of this thread.
    pub fn new() -> Self {
        // SAFETY: a plain call that only changes this thread. When it fails the PC sleeps as it always did.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Self { _same_thread: PhantomData }
    }
}

impl Default for Awake {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/awake.rs"]
mod tests;
