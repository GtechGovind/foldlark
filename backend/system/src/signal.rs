//! Waiting without looking again and again: a thread sleeps until something really happens.

use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_FAILED, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects},
    },
    core::PCWSTR,
};

/// Wakes a waiting thread from another one. Once set, it stays set.
#[derive(Debug)]
pub struct Signal(OwnedHandle);

impl Signal {
    pub fn new() -> io::Result<Self> {
        // SAFETY: no pointers are passed, and the new handle has no other owner.
        unsafe { Ok(Self(OwnedHandle::from_raw_handle(CreateEventW(None, true, false, PCWSTR::null())?.0))) }
    }

    pub fn set(&self) {
        // SAFETY: the handle is an open event. Setting it cannot fail then.
        let _ = unsafe { SetEvent(self.handle()) };
    }

    pub fn is_set(&self) -> bool {
        self.wait(Duration::ZERO)
    }

    /// Sleeps until it is set, which gives true, or until `limit` has passed.
    pub fn wait(&self, limit: Duration) -> bool {
        wait_any(&[self.handle()], Some(limit)).is_some()
    }

    /// For waiting on several things at once. Valid as long as the signal lives.
    pub fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}

/// Sleeps until one of `handles` is set and gives its place, the first when several are.
/// `None` when `limit` has passed.
pub fn wait_any(handles: &[HANDLE], limit: Option<Duration>) -> Option<usize> {
    // SAFETY: waiting changes nothing, and a handle that is no longer open only makes the call fail.
    let result = unsafe { WaitForMultipleObjects(handles, false, limit.map_or(INFINITE, milliseconds)) };
    if result == WAIT_FAILED {
        // Never seen. Without this, a caller in a loop would keep a processor busy.
        thread::sleep(limit.unwrap_or(Duration::from_secs(1)));
    }
    let place = result.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
    (place < handles.len()).then_some(place)
}

/// Rounded up, or the last part of a millisecond would be spent asking over and over.
fn milliseconds(limit: Duration) -> u32 {
    u32::try_from(limit.as_micros().div_ceil(1000)).unwrap_or(INFINITE - 1)
}

#[cfg(test)]
#[path = "../tests/unit/signal.rs"]
mod tests;
