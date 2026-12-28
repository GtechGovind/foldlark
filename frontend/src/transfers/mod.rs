//! Copies, moves, deletes and undo: questions, progress and history.

mod admin;
pub(crate) mod confirm;
mod conflict;
mod errors;
mod history;
mod holders;
mod keep;
mod links;
mod notice;
mod panel;
pub(crate) mod parts;
mod password;
mod picker;
mod queue;
mod stopped;
mod taskbar;
#[cfg(test)]
#[path = "../../tests/unit/transfers/test_place.rs"]
mod test_place;
#[cfg(test)]
#[path = "../../tests/unit/transfers.rs"]
mod tests;
#[cfg(test)]
#[path = "../../tests/unit/transfers/ask.rs"]
mod tests_ask;
#[cfg(test)]
#[path = "../../tests/unit/transfers/holders.rs"]
mod tests_holders;
#[cfg(test)]
#[path = "../../tests/unit/transfers/keep.rs"]
mod tests_keep;
#[cfg(test)]
#[path = "../../tests/unit/transfers/notice.rs"]
mod tests_notice;
#[cfg(test)]
#[path = "../../tests/unit/transfers/picker.rs"]
mod tests_picker;
#[cfg(test)]
#[path = "../../tests/unit/transfers/queue.rs"]
mod tests_queue;
pub mod words;
mod work;

use std::{path::Path, rc::Rc, time::Duration};

use backend_core::{
    items::{ItemKind, ItemPath},
    operations::{LinkKind, conflicts::Answer},
    settings::SameName,
};
use backend_engine::{
    operations::{Care, Event, Question, Reply, Summary, Task},
    shell::Content,
};
use gpui::{AnyWindowHandle, Context, EventEmitter, SharedString, WeakEntity, Window};
use gpui_component::WindowExt;

use crate::{
    app::{Backend, FileWork, Run},
    ui::text::{t, t_with},
};
pub use confirm::{WIDTH, ask_sync_delete, body};
use conflict::Asked;
pub use errors::{error, is_about_archives};
use history::HistoryList;
pub use keep::{history_changed, is_working, stop, window_closed};
pub use parts::{question, sheet};
pub use taskbar::progress;
pub use words::name;
use work::Work;

/// Work that ends sooner is not shown, because it would only flash.
const SHOW_AFTER: Duration = Duration::from_millis(400);
/// How long a line stays that asks for nothing.
const MINOR: Duration = Duration::from_secs(6);

/// Whether the panel is in sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Closed,
    /// Opened by itself, because something has to be told. It closes when that is settled.
    Told,
    /// Opened by the user, who closes it too.
    Asked,
}

/// File work and its panel. The window places the small card of it in the sidebar.
pub struct Transfers {
    this: WeakEntity<Self>,
    run: Run,
    /// It may be closed while the work goes on.
    window: AnyWindowHandle,
    panel: Panel,
    works: Vec<Work>,
    next_id: usize,
    history: HistoryList,
    /// Things about the history the user must know, until they close them.
    notices: Vec<SharedString>,
    /// How the last work ended, for people who hear the window.
    said: SharedString,
}

/// Work has ended, and the window may have to follow it.
pub struct Ended {
    /// What [`Transfers::start`] gave for this work.
    pub id: usize,
    /// Parts were joined, and nothing was there to compare them with.
    pub unchecked: bool,
    pub task: Task,
    /// The new file or folder.
    pub made: Option<ItemPath>,
    /// What came into the folder of a copy or move.
    pub placed: Vec<ItemPath>,
    pub all_done: bool,
    /// Why the whole job ended early or never began.
    pub problem: Option<&'static str>,
    /// Where the items of [`Task::Fetch`] are now.
    pub fetched: Vec<ItemPath>,
}

impl EventEmitter<Ended> for Transfers {}

impl Transfers {
    pub fn new(run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            this: cx.weak_entity(),
            run,
            window: window.window_handle(),
            panel: Panel::Closed,
            works: Vec::new(),
            next_id: 0,
            history: HistoryList::default(),
            notices: Vec::new(),
            said: SharedString::default(),
        };
        // Reading it also settles what a crash cut off.
        this.read_history(cx);
        this.join(window, cx);
        this
    }

    /// Asks what must be asked, then does the work and shows its progress. Gives the number of this work.
    pub fn start(&mut self, work: FileWork, _: &mut Window, cx: &mut Context<Self>) -> usize {
        let task = match work {
            FileWork::Import(import) => Task::Import(import),
            FileWork::Open(items) => Task::Open(items),
            FileWork::Copy { items, to } => Task::Copy { items, to },
            FileWork::Move { items, to } => Task::Move { items, to },
            FileWork::Link { items, to } => Task::Link { items, to, kind: LinkKind::Shortcut },
            FileWork::Rename { item, name } => Task::Rename { item, name },
            FileWork::RenameMany(items) => Task::RenameMany(items),
            FileWork::Nest { folder, names } => Task::Nest { folder, names },
            FileWork::NewFolder { inside } => {
                Task::New { inside, name: t("transfers.new_folder").into(), kind: ItemKind::Folder }
            }
            FileWork::NewFile { inside } => {
                Task::New { inside, name: t("transfers.new_file").into(), kind: ItemKind::File }
            }
            FileWork::Paste { inside, content } => {
                let (name, content) = match content {
                    Content::Picture(content) => ("transfers.new_picture", content),
                    Content::Text(content) => ("transfers.new_text", content),
                };
                Task::Save { inside, name: t(name).into(), content: content.into() }
            }
            FileWork::Gather(items) => Task::Gather { items, name: t("transfers.new_folder").into() },
            FileWork::Save { inside, name, content } => Task::Save { inside, name, content: content.into() },
            FileWork::Split { item, size } => Task::Split { item, size },
            FileWork::Sort(files) => Task::Sort(files),
            FileWork::Join(first) => Task::Join(first),
            FileWork::Pictures { items, change, replace } => Task::Pictures { items, change, replace },
            FileWork::Delete { items, forever } => {
                let (use_bin, ask) = Backend::engine(cx)
                    .settings
                    .read(|settings| (settings.use_recycle_bin, settings.ask_before_delete));
                Task::Delete { items, forever: forever || !use_bin, ask }
            }
            FileWork::DeleteCopies(copies) => {
                let use_bin = Backend::engine(cx).settings.read(|settings| settings.use_recycle_bin);
                Task::DeleteCopies { copies, forever: !use_bin }
            }
            FileWork::Sync { folders, changes } => Task::Sync { folders, changes },
            FileWork::CopyPairs(items) => Task::Again { items, moving: false },
            FileWork::DeleteAsking(items) => {
                let use_bin = Backend::engine(cx).settings.read(|settings| settings.use_recycle_bin);
                Task::Delete { items, forever: !use_bin, ask: true }
            }
            FileWork::Edit { items, changes, inside } => Task::Edit { items, changes, inside },
            FileWork::RestoreVersion { version, to } => Task::Again { items: vec![(version, to)], moving: false },
            FileWork::Restore(items) => Task::Restore(items),
            FileWork::EmptyRecycleBin(drive) => Task::EmptyRecycleBin(drive),
            FileWork::Extract { archives, to, layout } => Task::Extract { archives, to, layout },
            FileWork::Pack { items, to, how } => Task::Pack { items, to, how },
            FileWork::Burn(items) => Task::Burn(items),
            FileWork::Test(archives) => Task::Test(archives),
            FileWork::Fetch { items, reason } => Task::Fetch { items, reason },
            FileWork::Undo => Task::Undo(None),
            FileWork::Redo => Task::Redo(None),
        };
        self.begin(task, cx)
    }

    fn begin(&mut self, task: Task, cx: &mut Context<Self>) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let engine = Backend::engine(cx);
        let care = engine.settings.read(|settings| Care {
            verify: settings.verify_copies,
            exact: settings.exact_copies,
            quiet: settings.quiet_copies,
        });
        let job = engine.operations.start_with(task.clone(), care).map(Rc::new).ok();
        let mut work = Work::new(id, task, job.clone());
        if let Some(job) = job {
            let reader = keep::listen(id, job, cx);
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
            self.panel = self.panel.told();
        }
        self.works.push(work);
        // The same words twice would not be spoken.
        self.said = SharedString::default();
        cx.notify();
        id
    }

    fn work(&mut self, id: usize) -> Option<&mut Work> {
        self.works.iter_mut().find(|work| work.id == id)
    }

    /// Without a window, questions and bad news wait for the next one.
    fn heard(&mut self, id: usize, event: Event, window: Option<&mut Window>, cx: &mut Context<Self>) {
        cx.notify();
        let Some(work) = self.work(id) else { return };
        work.waiting = matches!(event, Event::Waiting);
        match event {
            Event::Waiting => {}
            Event::Progress(progress) => work.progress = progress,
            Event::Failed(failures) => work.failures.extend(failures),
            Event::Ask(_) if work.stopping => {}
            Event::Ask(question) => {
                if let Some(reply) = settled(&question, cx) {
                    if let Some(job) = &work.job {
                        job.reply(reply);
                    }
                    return;
                }
                work.question = Some(question);
                if let Some(window) = window {
                    self.ask(id, window, cx);
                }
            }
            Event::Finished(summary) => self.finished(id, summary, window, cx),
        }
    }

    /// Shows the open question of this work.
    fn ask(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        match work.question.clone() {
            None => {}
            Some(Question::Conflict { conflict, waiting, for_good }) => {
                work.conflict = Some(Asked::new(id, conflict, waiting, for_good, cx));
                self.show_conflict(id, window, cx);
            }
            Some(question) => {
                let view = cx.weak_entity();
                let dialog = match &question {
                    Question::Password { archive, wrong } => password::open(view, id, archive, *wrong, window, cx),
                    _ => confirm::open(view, id, confirm::steps(&question), window, cx),
                };
                if let Some(work) = self.work(id) {
                    work.dialog = Some(dialog);
                }
            }
        }
    }

    fn finished(&mut self, id: usize, summary: Summary, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        work.question = None;
        // What was collected for the disc before needs no second copy.
        let collected = if matches!(work.task, Task::Burn(_)) { summary.identical } else { 0 };
        let all_done = summary.done + collected > 0
            && summary.failed == 0
            && summary.skipped == 0
            && summary.problem.is_none()
            && !summary.cancelled;
        let ended = Ended {
            id,
            task: work.task.clone(),
            made: summary.made.clone(),
            placed: summary.placed.clone(),
            all_done,
            problem: summary.problem,
            unchecked: summary.unchecked,
            fetched: summary.fetched.clone(),
        };
        work.job = None;
        // Trying again later must not take back something newer.
        if let (Task::Undo(id) | Task::Redo(id), Some(reversed)) = (&mut work.task, summary.reversed) {
            *id = Some(reversed);
        }
        work.summary = summary;
        work.find_ways_out();
        let has_news = work.has_news();
        self.said = notice::ended(work).join(": ").into();
        cx.emit(ended);
        self.tell_end(id, cx);
        if let Some(window) = window {
            self.close_question(id, window, cx);
            if let Some(work) = self.work(id).filter(|work| stopped::needs_dialog(work)) {
                stopped::open(cx.weak_entity(), work, window, cx);
            }
        }
        if let Some(work) = self.work(id).filter(|work| work.is_minor()) {
            let timer = cx.background_executor().timer(MINOR);
            work._readers = [
                gpui::Task::ready(()),
                cx.spawn(async move |this, cx| {
                    timer.await;
                    // The window may be closed by now.
                    let _ = this.update(cx, |this, cx| this.forget(id, cx));
                }),
            ];
        }
        if has_news {
            self.panel = self.panel.told();
            self.find_holders(id, cx);
        } else {
            self.works.retain(|work| work.id != id);
            self.close_empty_panel();
        }
        self.read_history(cx);
    }

    fn close_question(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        work.question = None;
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
    fn close(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        if let Some(job) = &work.job {
            job.stop();
            work.stopping = true;
            self.close_question(id, window, cx);
        } else {
            work.give_up();
            self.forget(id, cx);
        }
        cx.notify();
    }

    fn forget(&mut self, id: usize, cx: &mut Context<Self>) {
        self.works.retain(|work| work.id != id);
        self.close_empty_panel();
        cx.notify();
    }

    /// Shows the question about two items with one name, unless it is in sight already.
    fn show_conflict(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.work(id).is_some_and(|work| work.conflict.is_some() && work.dialog.is_none()) {
            let dialog = conflict::open(cx.weak_entity(), id, window, cx);
            if let Some(work) = self.work(id) {
                work.dialog = Some(dialog);
            }
            self.close_empty_panel();
        }
    }

    /// The user looks at the files first. The panel leads back to the question.
    fn put_off(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(work) = self.work(id) {
            work.dialog = None;
            self.panel = self.panel.told();
            cx.notify();
        }
    }

    fn show_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.panel = panel;
        cx.notify();
    }

    fn close_empty_panel(&mut self) {
        if self.panel == Panel::Told && self.notices.is_empty() && !self.works.iter().any(Work::is_visible) {
            self.panel = Panel::Closed;
        }
    }

    /// Does `task` in place of the ended work with this id.
    fn instead(&mut self, id: usize, task: Task, cx: &mut Context<Self>) {
        self.works.retain(|work| work.id != id);
        self.close_empty_panel();
        self.begin(task, cx);
    }

    /// Jobs that are running now, for the status bar.
    pub fn running(&self) -> usize {
        self.works.iter().filter(|work| work.job.is_some()).count()
    }

    fn tell_damaged(&mut self, copy: &Path, cx: &mut Context<Self>) {
        self.tell(t_with("transfers.history.damaged", copy.display()), cx);
    }

    fn tell(&mut self, notice: String, cx: &mut Context<Self>) {
        self.notices.push(notice.into());
        self.show_panel(self.panel.told(), cx);
    }
}

impl Panel {
    /// What the user opened stays theirs.
    fn told(self) -> Self {
        if self == Self::Closed { Self::Told } else { self }
    }
}

/// The answer that the user gave for all times in Settings. What cannot come back is always asked.
fn settled(question: &Question, cx: &gpui::App) -> Option<Reply> {
    let Question::Conflict { for_good, .. } = question else { return None };
    let answer = match Backend::engine(cx).settings.read(|settings| settings.same_name) {
        SameName::Ask => return None,
        SameName::KeepBoth => Answer::KeepBoth,
        SameName::Skip => Answer::Skip,
        SameName::NewerOnly if !for_good => Answer::NewerOnly,
        SameName::Replace if !for_good => Answer::Replace,
        SameName::NewerOnly | SameName::Replace => return None,
    };
    Some(Reply::Conflict { answer, same_for_the_rest: false })
}
