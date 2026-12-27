//! Copies, moves, deletes and undo: questions, progress and history.

mod confirm;
mod conflict;
mod draw;
mod history;
#[cfg(test)]
mod test_place;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ask;
mod words;

use std::{path::Path, rc::Rc, time::Duration};

use backend_core::items::{ItemKind, ItemPath};
use backend_engine::operations::{
    Event, Failure, Job, Progress, Question, Reply, Summary, Task, delete_for_good, retry,
};
use gpui::{Context, EventEmitter, SharedString, Window};
use gpui_component::{WindowExt, dialog::DialogId};

use crate::{
    app::{Backend, Command, FileWork, Run},
    ui::text::{t, t_with},
};
use conflict::Asked;
use history::HistoryList;

/// Work that ends sooner is not shown, because it would only flash.
const SHOW_AFTER: Duration = Duration::from_millis(400);

/// Trying again would end the same way.
const HOPELESS: [&str; 10] = [
    "bad_name",
    "deleted_for_good",
    "empty_name",
    "ends_with_dot_or_space",
    "file_too_large",
    "forbidden_character",
    "into_itself",
    "missing",
    "name_too_long",
    "reserved_name",
];

/// The docked panel. Empty when nothing runs and nothing went wrong.
pub struct Transfers {
    run: Run,
    works: Vec<Work>,
    next_id: usize,
    history: HistoryList,
    /// Things about the history the user must know, until they close them.
    notices: Vec<SharedString>,
}

/// Work has ended, and the window may have to follow it.
pub struct Ended {
    pub task: Task,
    /// The new file or folder.
    pub made: Option<ItemPath>,
    pub all_done: bool,
}

impl EventEmitter<Ended> for Transfers {}

/// One job, and afterwards what went wrong with it.
struct Work {
    id: usize,
    task: Task,
    /// `None` once it has ended.
    job: Option<Rc<Job>>,
    shown: bool,
    waiting: bool,
    /// Cancelled, but Windows has not stopped yet.
    stopping: bool,
    progress: Progress,
    conflict: Option<Asked>,
    /// An open yes or no question.
    dialog: Option<DialogId>,
    failures: Vec<Failure>,
    summary: Summary,
    /// What the buttons do after it ended: try again, and delete what the Recycle Bin refused.
    again: Option<Rc<Task>>,
    for_good: Option<Rc<Task>>,
    /// Dropping them stops the job.
    _readers: [gpui::Task<()>; 2],
}

impl Transfers {
    pub fn new(run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this =
            Self { run, works: Vec::new(), next_id: 0, history: HistoryList::default(), notices: Vec::new() };
        // Reading it also settles what a crash cut off.
        this.read_history(window, cx);
        this
    }

    /// Asks what must be asked, then does the work and shows its progress.
    pub fn start(&mut self, work: FileWork, window: &mut Window, cx: &mut Context<Self>) {
        let task = match work {
            FileWork::Copy { items, to } => Task::Copy { items, to },
            FileWork::Move { items, to } => Task::Move { items, to },
            FileWork::Link { .. } => return (self.run)(Command::Tell("transfers.no_links"), window, cx),
            FileWork::Rename { item, name } => Task::Rename { item, name },
            FileWork::NewFolder { inside } => {
                Task::New { inside, name: t("transfers.new_folder").into(), kind: ItemKind::Folder }
            }
            FileWork::NewFile { inside } => {
                Task::New { inside, name: t("transfers.new_file").into(), kind: ItemKind::File }
            }
            FileWork::Delete { items, forever } => Task::Delete { items, forever },
            FileWork::Restore(items) => Task::Restore(items),
            FileWork::EmptyRecycleBin => Task::EmptyRecycleBin(None),
            FileWork::Undo => Task::Undo(None),
            FileWork::Redo => Task::Redo(None),
        };
        self.begin(task, window, cx);
    }

    fn begin(&mut self, task: Task, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.next_id;
        self.next_id += 1;
        let job = Backend::engine(cx).operations.start(task.clone()).map(Rc::new).ok();
        let mut work = Work {
            id,
            task,
            job: job.clone(),
            shown: false,
            waiting: false,
            stopping: false,
            progress: Progress::default(),
            conflict: None,
            dialog: None,
            failures: Vec::new(),
            summary: Summary::default(),
            again: None,
            for_good: None,
            _readers: [gpui::Task::ready(()), gpui::Task::ready(())],
        };
        if let Some(job) = job {
            let reader = cx.spawn_in(window, async move |this, cx| {
                while let Some(event) = job.next().await {
                    if this.update_in(cx, |this, window, cx| this.heard(id, event, window, cx)).is_err() {
                        return;
                    }
                }
            });
            let timer = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SHOW_AFTER).await;
                // The window may be closed by now.
                let _ = this.update(cx, |this, cx| {
                    if let Some(work) = this.work(id) {
                        work.shown = true;
                        cx.notify();
                    }
                });
            });
            work._readers = [reader, timer];
        } else {
            // Windows gave us no thread.
            work.summary.problem = Some("failed");
            work.find_ways_out();
        }
        self.works.push(work);
        cx.notify();
    }

    fn work(&mut self, id: usize) -> Option<&mut Work> {
        self.works.iter_mut().find(|work| work.id == id)
    }

    fn heard(&mut self, id: usize, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(work) = self.work(id) else { return };
        work.waiting = matches!(event, Event::Waiting);
        match event {
            Event::Waiting => {}
            Event::Progress(progress) => work.progress = progress,
            Event::Failed(failures) => work.failures.extend(failures),
            Event::Ask(_) if work.stopping => {}
            Event::Ask(Question::Conflict { conflict, waiting, for_good }) => {
                work.conflict = Some(Asked::new(id, conflict, waiting, for_good, cx));
            }
            Event::Ask(question) => {
                let steps = confirm::steps(&question);
                let dialog = confirm::open(cx.weak_entity(), id, steps, window, cx);
                if let Some(work) = self.work(id) {
                    work.dialog = Some(dialog);
                }
            }
            Event::Finished(summary) => self.finished(id, summary, window, cx),
        }
    }

    fn finished(&mut self, id: usize, summary: Summary, window: &mut Window, cx: &mut Context<Self>) {
        self.close_question(id, window, cx);
        if let Some(work) = self.work(id) {
            let all_done = summary.done > 0
                && summary.failed == 0
                && summary.skipped == 0
                && summary.problem.is_none()
                && !summary.cancelled;
            cx.emit(Ended { task: work.task.clone(), made: summary.made.clone(), all_done });
            work.job = None;
            // Trying again later must not take back something newer.
            if let (Task::Undo(id) | Task::Redo(id), Some(reversed)) = (&mut work.task, summary.reversed) {
                *id = Some(reversed);
            }
            work.summary = summary;
            work.find_ways_out();
            if !work.has_news() {
                self.works.retain(|work| work.id != id);
            }
        }
        self.read_history(window, cx);
    }

    fn close_question(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        if let Some(asked) = work.conflict.take() {
            asked.free(window, cx);
        }
        if let Some(dialog) = work.dialog.take() {
            window.close_dialog_by_id(dialog, cx);
        }
    }

    /// Answers the open question. A second answer to the same one does nothing.
    fn answer(&mut self, id: usize, reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        if work.conflict.is_none() && work.dialog.is_none() {
            return;
        }
        if let Some(job) = &work.job {
            job.reply(reply);
        }
        self.close_question(id, window, cx);
        cx.notify();
    }

    /// Stops running work, or closes the message of work that has ended.
    fn close(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        if let Some(job) = &work.job {
            job.stop();
            work.stopping = true;
        } else {
            self.works.retain(|work| work.id != id);
        }
        cx.notify();
    }

    /// Does `task` in place of the ended work with this id.
    fn instead(&mut self, id: usize, task: Task, window: &mut Window, cx: &mut Context<Self>) {
        self.works.retain(|work| work.id != id);
        self.begin(task, window, cx);
    }

    /// Jobs that are running now, for the status bar.
    pub fn running(&self) -> usize {
        self.works.iter().filter(|work| work.job.is_some()).count()
    }

    fn tell_damaged(&mut self, copy: &Path) {
        self.notices.push(t_with("transfers.history.damaged", copy.display()).into());
    }
}

impl Work {
    /// Whether the user has to know how it ended. Work that simply worked needs no message.
    fn has_news(&self) -> bool {
        let end = &self.summary;
        !self.failures.is_empty()
            || end.problem.is_some()
            || end.history_problem.is_some()
            || end.identical > 0
            || end.cannot_undo > 0
            || (end.cancelled && end.done > 0)
    }

    fn find_ways_out(&mut self) {
        let can_change = |code: &str| !HOPELESS.contains(&code);
        let failures: Vec<_> = self.failures.iter().filter(|failure| can_change(failure.code)).cloned().collect();
        self.again = if self.failures.is_empty() {
            self.summary.problem.filter(|code| can_change(code)).map(|_| self.task.clone())
        } else {
            (!failures.is_empty()).then(|| retry(&self.task, &failures)).flatten()
        }
        .map(Rc::new);
        self.for_good = delete_for_good(&self.failures).map(Rc::new);
    }

    fn is_visible(&self) -> bool {
        self.shown || self.job.is_none() || !self.failures.is_empty()
    }
}
