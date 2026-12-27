//! Work that runs away from the window and can always be stopped.

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

/// Batches that may wait for the window before the worker pauses.
const WAITING_EVENTS: usize = 64;

/// Tells a worker to stop. The worker checks it between small steps.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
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
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn results_arrive_in_order_and_then_end() {
        let running = Running::start("test", |events, _| {
            for number in 0..200 {
                events.send(number);
            }
        })
        .unwrap();
        let all: Vec<i32> = std::iter::from_fn(|| running.next_blocking()).collect();
        assert_eq!(all, (0..200).collect::<Vec<_>>());
    }

    #[test]
    fn dropping_the_job_stops_the_worker() {
        let (stopped, wait) = mpsc::channel();
        let running = Running::<()>::start("test", move |_, cancel| {
            while !cancel.is_stopped() {
                thread::sleep(Duration::from_millis(1));
            }
            stopped.send(()).unwrap();
        })
        .unwrap();
        drop(running);
        assert!(wait.recv_timeout(Duration::from_secs(2)).is_ok());
    }
}
