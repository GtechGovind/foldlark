//! Threads for code of other programs. Each job has its own, because one that hangs must hold nobody else.

use std::{
    sync::{
        atomic::{AtomicI32, Ordering},
        mpsc::channel,
    },
    thread,
};

use windows::Win32::{
    System::Ole::{OleInitialize, OleUninitialize},
    UI::Shell::{SHCreateThreadRef, SHSetInstanceExplorer},
};

/// How many parts of other programs still work in the background. One is our own.
static WORKING: AtomicI32 = AtomicI32::new(0);

/// Lets add-ons say that they are still busy, the way they tell File Explorer.
pub fn keep_alive() {
    // SAFETY: the counter lives as long as the program. Without it we close a little too early at worst.
    unsafe {
        let mut ours = None;
        if SHCreateThreadRef(WORKING.as_ptr(), &mut ours).is_ok() {
            SHSetInstanceExplorer(ours.as_ref());
            // Ours must never reach zero.
            std::mem::forget(ours);
        }
    }
}

pub fn others_are_working() -> bool {
    WORKING.load(Ordering::Relaxed) > 1
}

/// Runs `work` on a new thread that may use windows and everything of the Windows shell.
/// Nobody waits for the thread itself.
pub fn start(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), &'static str> {
    let run = move || {
        // SAFETY: a new thread, closed below after `work` dropped all of its objects.
        let ready = unsafe { OleInitialize(None) };
        work();
        if ready.is_ok() {
            // SAFETY: balances the call above.
            unsafe { OleUninitialize() };
        }
    };
    thread::Builder::new().name(name.into()).spawn(run).map(drop).map_err(|_| "no_thread")
}

/// Runs `work` on such a thread and waits for it, however long the user leaves its windows open.
pub fn wait_for<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Result<T, &'static str> {
    let (sender, result) = channel();
    start("job", move || {
        // Nobody listens any more only when the plugin ends.
        let _ = sender.send(work());
    })?;
    result.recv().map_err(|_| "failed")?
}
