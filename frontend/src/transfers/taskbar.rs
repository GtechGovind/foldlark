//! All file work as one bar on the taskbar icon.

use backend_engine::taskbar::TaskbarProgress;
use gpui::App;

use super::{Work, keep::everywhere, parts::part};

/// What the icon needs to know of one job.
#[derive(Clone, Copy, Debug)]
enum Seen {
    /// From 0 to 1, or `None` while it is still being counted.
    Runs(Option<f32>),
    Asks(f32),
    /// Bad news that the user has not closed.
    Failed,
}

/// How far the work of all windows is together.
pub fn progress(cx: &App) -> TaskbarProgress {
    let works = everywhere(cx).iter().flat_map(|one| &one.read(cx).works);
    let seen: Vec<_> = works.filter_map(seen).collect();
    all(&seen)
}

/// `None` for work that is too short to be shown.
fn seen(work: &Work) -> Option<Seen> {
    let is_counted = work.progress.items_total > 0 || work.progress.bytes_total > 0;
    let part = part(&work.progress);
    match work.job {
        Some(_) if work.question.is_some() => Some(Seen::Asks(part)),
        Some(_) => work.shown.then_some(Seen::Runs(is_counted.then_some(part))),
        None => (work.has_news() && !work.summary.cancelled).then_some(Seen::Failed),
    }
}

fn all(seen: &[Seen]) -> TaskbarProgress {
    let part = |one: &Seen| match one {
        Seen::Runs(part) => Some(part.unwrap_or(0.)),
        Seen::Asks(part) => Some(*part),
        Seen::Failed => None,
    };
    let parts: Vec<f32> = seen.iter().filter_map(part).collect();
    if parts.is_empty() {
        return if seen.is_empty() { TaskbarProgress::None } else { TaskbarProgress::Problem };
    }
    let together = (parts.iter().sum::<f32>() / parts.len() as f32 * 1000.) as u16;
    if seen.iter().any(|one| matches!(one, Seen::Asks(_))) {
        TaskbarProgress::Waits(together)
    } else if seen.iter().any(|one| matches!(one, Seen::Runs(Some(_)))) {
        TaskbarProgress::Part(together)
    } else {
        TaskbarProgress::Busy
    }
}

#[cfg(test)]
#[path = "../../tests/unit/transfers/taskbar.rs"]
mod tests;
