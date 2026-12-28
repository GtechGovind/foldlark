//! Work that runs away from the window and can always be stopped.

use std::{
    io,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use backend_system::signal::Signal;

/// Batches that may wait for the window before the worker pauses.
const WAITING_EVENTS: usize = 64;

/// Tells a worker to stop. The worker checks it between small steps.
#[derive(Clone, Default)]
pub struct Cancel(Arc<Stop>);

#[derive(Default)]
struct Stop {
    stopped: AtomicBool,
    /// Made only for a worker that sleeps.
    signal: Mutex<Option<Arc<Signal>>>,
    wakes: Mutex<Vec<Wake>>,
}

type Wake = Box<dyn Fn() + Send>;

impl Cancel {
    pub fn stop(&self) {
        // Before the lock, so `signal` either sees this or leaves its signal for us.
        self.0.stopped.store(true, Ordering::Relaxed);
        if let Some(signal) = &*self.0.signal.lock().unwrap_or_else(PoisonError::into_inner) {
            signal.set();
        }
        self.wakes().iter().for_each(|wake| wake());
    }

    pub fn is_stopped(&self) -> bool {
        self.0.stopped.load(Ordering::Relaxed)
    }

    /// Is set on [`Self::stop`]. For a worker that sleeps until something happens, instead of looking all the time.
    pub fn signal(&self) -> io::Result<Arc<Signal>> {
        let mut made = self.0.signal.lock().unwrap_or_else(PoisonError::into_inner);
        let signal = match &*made {
            Some(signal) => signal.clone(),
            None => made.insert(Arc::new(Signal::new()?)).clone(),
        };
        if self.is_stopped() {
            signal.set();
        }
        Ok(signal)
    }

    /// Calls `wake` on [`Self::stop`], from any thread. For a job that sleeps until one of several things happens.
    /// Say it once, because it is kept as long as the job.
    pub fn on_stop(&self, wake: impl Fn() + Send + 'static) {
        let mut wakes = self.wakes();
        if self.is_stopped() {
            wake();
        }
        wakes.push(Box::new(wake));
    }

    fn wakes(&self) -> MutexGuard<'_, Vec<Wake>> {
        self.0.wakes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The worker's side: where it sends results.
pub struct Events<T>(async_channel::Sender<T>);

impl<T> Events<T> {
    /// Sends one result. Returns false when nobody listens any more, so the worker can stop.
    pub fn send(&self, event: T) -> bool {
        self.0.send_blocking(event).is_ok()
    }
}

/// The window's side of a job. Dropping it cancels the work.
pub struct Running<T> {
    events: async_channel::Receiver<T>,
    cancel: Cancel,
}

impl<T: Send + 'static> Running<T> {
    /// Runs `work` on its own thread, named `name` for debugging.
    pub fn start(name: &str, work: impl FnOnce(&Events<T>, &Cancel) + Send + 'static) -> io::Result<Self> {
        let (sender, events) = async_channel::bounded(WAITING_EVENTS);
        let cancel = Cancel::default();
        let worker_cancel = cancel.clone();
        thread::Builder::new().name(name.into()).spawn(move || work(&Events(sender), &worker_cancel))?;
        Ok(Self { events, cancel })
    }

    /// The next result, or `None` when the work has ended.
    pub async fn next(&self) -> Option<T> {
        self.events.recv().await.ok()
    }

    /// Whether a result is here that nobody has taken yet.
    pub fn is_waiting(&self) -> bool {
        !self.events.is_empty()
    }

    /// Like [`Self::next`], for tests and plugins that may wait. Never call it from the window.
    pub fn next_blocking(&self) -> Option<T> {
        self.events.recv_blocking().ok()
    }
}

impl<T> Drop for Running<T> {
    fn drop(&mut self) {
        self.cancel.stop();
    }
}

#[cfg(test)]
#[path = "../tests/unit/running.rs"]
mod tests;
