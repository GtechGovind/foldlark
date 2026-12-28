//! Work that must not be felt.

use std::{
    sync::{Arc, Mutex, PoisonError, Weak},
    thread,
};

use rayon::{ThreadPool, ThreadPoolBuilder};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
};

/// Lets everything else go first from now on: this thread gets the processor, the disk and memory
/// only as far as nobody else wants them. Windows does this for its own search too.
pub fn begin() {
    // SAFETY: changes this thread only. If it fails, the thread is as fast as any other.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
}

/// Back to normal, for work that someone waits for.
pub fn end() {
    // SAFETY: as above. It fails when `begin` was not called, and then nothing needs to change.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END) };
}

/// The threads that read whole drives, shared by all drives. They exist only while a drive is being read.
#[derive(Default)]
pub struct Workers(Mutex<Weak<ThreadPool>>);

impl Workers {
    /// The running threads, or new ones. They end when the last user lets go. `None` when Windows gives none.
    pub fn get(&self) -> Option<Arc<ThreadPool>> {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(running) = last.upgrade() {
            return Some(running);
        }
        // More threads hardly read faster, because most of the time is spent inside Windows.
        let count = thread::available_parallelism().map_or(1, |all| (all.get() / 4).clamp(1, 4));
        let pool = ThreadPoolBuilder::new()
            .num_threads(count)
            .thread_name(|_| "index-scan".into())
            .start_handler(|_| begin())
            .build();
        let pool = Arc::new(pool.ok()?);
        *last = Arc::downgrade(&pool);
        Some(pool)
    }

    /// No drive is being read.
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).strong_count() == 0
    }
}

#[cfg(test)]
#[path = "../tests/unit/background.rs"]
mod tests;
