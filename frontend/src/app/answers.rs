//! How a view hears what the engine found. The work stops when the task is dropped or the view is gone.

use std::io;

use backend_engine::Running;
use gpui::{Context, Task, Window};

/// Gives each result to the view as it comes.
pub fn read_each<V: 'static, T: Send + 'static>(
    job: Running<T>,
    cx: &Context<V>,
    heard: impl FnMut(&mut V, T, &mut Context<V>) + 'static,
) -> Task<()> {
    read_to_end(job, cx, heard, |_, _| {})
}

/// Like [`read_each`], and says when nothing more comes.
pub fn read_to_end<V: 'static, T: Send + 'static>(
    job: Running<T>,
    cx: &Context<V>,
    mut heard: impl FnMut(&mut V, T, &mut Context<V>) + 'static,
    ended: impl FnOnce(&mut V, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn(async move |view, cx| {
        while let Some(result) = job.next().await {
            if view.update(cx, |view, cx| heard(view, result, cx)).is_err() {
                return;
            }
        }
        // The view may be gone by now.
        let _ = view.update(cx, ended);
    })
}

/// Like [`read_each`], for a view that needs its window.
pub fn read_each_in<V: 'static, T: Send + 'static>(
    job: Running<T>,
    window: &Window,
    cx: &Context<V>,
    mut heard: impl FnMut(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn_in(window, async move |view, cx| {
        while let Some(result) = job.next().await {
            if view.update_in(cx, |view, window, cx| heard(view, result, window, cx)).is_err() {
                return;
            }
        }
    })
}

/// The one result of a job. The codes are for a job that got no thread, and for one that ended without a result.
pub async fn answer<T: Send + 'static, C: Send + 'static>(
    job: io::Result<Running<Result<T, C>>>,
    no_thread: C,
    no_answer: C,
) -> Result<T, C> {
    match job {
        Ok(job) => job.next().await.unwrap_or(Err(no_answer)),
        Err(_) => Err(no_thread),
    }
}
