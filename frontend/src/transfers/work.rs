//! One job of the user, and how it ended.

use std::rc::Rc;

use backend_engine::operations::{Failure, Job, Progress, Question, Summary, Task, as_admin, delete_for_good, retry};
use gpui_component::dialog::DialogId;

use super::conflict::Asked;

/// Trying again would end the same way.
const HOPELESS: [&str; 31] = [
    "archive_cannot_lock",
    "archive_damaged",
    "archive_device_name",
    "archive_disc_only",
    "archive_link",
    "archive_name_twice",
    "archive_no_library",
    "archive_other_lock",
    "archive_read_only",
    "archive_special",
    "archive_too_deep",
    "archive_too_many",
    "archive_unknown",
    "archive_unsafe_name",
    "bad_name",
    "deleted_for_good",
    "empty_name",
    "ends_with_dot_or_space",
    "file_too_large",
    "forbidden_character",
    "has_links",
    "has_other_names",
    "into_itself",
    "missing",
    "name_too_long",
    "not_local",
    "plugin_missing",
    "plugin_other_version",
    "reserved_name",
    "too_many",
    "windows_folder",
];

/// One job, and afterwards what went wrong with it.
pub struct Work {
    pub id: usize,
    pub task: Task,
    /// `None` once it has ended.
    pub job: Option<Rc<Job>>,
    pub shown: bool,
    pub waiting: bool,
    /// Cancelled, but Windows has not stopped yet.
    pub stopping: bool,
    pub progress: Progress,
    /// Not answered yet. `conflict` and `dialog` show it in the window.
    pub question: Option<Question>,
    pub conflict: Option<Asked>,
    /// The dialog of the open question.
    pub dialog: Option<DialogId>,
    pub failures: Vec<Failure>,
    pub summary: Summary,
    /// What the buttons do after it ended: try again, delete what the Recycle Bin refused, and do with admin
    /// rights what Windows refused.
    pub again: Option<Rc<Task>>,
    pub for_good: Option<Rc<Task>>,
    pub as_admin: Option<Rc<Task>>,
    /// Dropping them stops the job.
    pub _readers: [gpui::Task<()>; 2],
}

impl Work {
    /// Whether the user has to know how it ended. Work that simply worked needs no message.
    pub fn has_news(&self) -> bool {
        let end = &self.summary;
        !self.failures.is_empty()
            || end.problem.is_some()
            || end.history_problem.is_some()
            || (end.identical > 0 && !matches!(self.task, Task::Burn(_)))
            || end.cannot_undo > 0
            || (end.cancelled && end.done > 0)
            || self.is_proved()
    }

    /// Archives were read to the end. Nothing changed, so only this message says it.
    pub fn is_proved(&self) -> bool {
        self.job.is_none() && self.summary.tested.is_some() && self.summary.done > 0 && !self.summary.cancelled
    }

    pub fn find_ways_out(&mut self) {
        let can_change = |code: &str| !HOPELESS.contains(&code);
        let failures: Vec<_> = self.failures.iter().filter(|failure| can_change(failure.code)).cloned().collect();
        self.again = if self.failures.is_empty() {
            self.summary.problem.filter(|code| can_change(code)).map(|_| self.task.clone())
        } else {
            (!failures.is_empty()).then(|| retry(&self.task, &failures)).flatten()
        }
        .map(Rc::new);
        self.for_good = delete_for_good(&self.failures).map(Rc::new);
        self.as_admin = as_admin(&self.task, &self.failures).map(Rc::new);
    }

    pub fn is_visible(&self) -> bool {
        self.shown || self.job.is_none() || !self.failures.is_empty() || self.has_hidden_question()
    }

    /// A question that the user has put off.
    pub fn has_hidden_question(&self) -> bool {
        self.conflict.is_some() && self.dialog.is_none()
    }
}
