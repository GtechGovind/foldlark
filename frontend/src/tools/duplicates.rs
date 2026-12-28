//! Finds files with the same content, and lets all but one of each go.

use backend_core::{
    items::ItemPath,
    operations::duplicates::{Copies, Keep},
};
use backend_engine::{
    duplicates::{Finding, LeftOut},
    operations::Task as Work,
};
use gpui::{Context, KeyDownEvent, Task, Window};

use super::rows::Rows;
use crate::app::{Backend, Command, FileWork, Run};

pub(super) enum State {
    Looking(Option<Finding>),
    Ready(LeftOut),
    Stopped,
}

/// A line of the list, by the number of its group and of its file in there.
#[derive(Clone, Copy)]
pub(super) enum Line {
    Title(usize),
    File(usize, usize),
}

/// What the button would do, and what the copies take now.
#[derive(Default)]
pub(super) struct Sum {
    pub going: usize,
    pub freed: u64,
    pub wasted: u64,
}

pub struct DuplicatesView {
    pub(super) run: Run,
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    pub(super) folder: ItemPath,
    pub(super) state: State,
    pub(super) copies: Vec<Copies>,
    pub(super) sum: Sum,
    pub(super) lines: Vec<Line>,
    pub(super) keep: Keep,
    pub(super) rows: Rows,
    /// Dropping it stops the search.
    pub(super) _work: Task<()>,
}

impl DuplicatesView {
    pub fn new(folder: ItemPath, run: Run, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            run,
            is_alone: true,
            folder,
            state: State::Stopped,
            copies: Vec::new(),
            sum: Sum::default(),
            lines: Vec::new(),
            keep: Keep::All,
            rows: Rows::new(cx),
            _work: Task::ready(()),
        };
        this.look(cx);
        this
    }

    /// Searches from the start.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        self.state = State::Looking(None);
        self.set_copies(Vec::new());
        cx.notify();
        let Ok(search) = Backend::engine(cx).duplicates.find(self.folder.clone()) else {
            self.state = State::Stopped;
            return;
        };
        self._work = cx.spawn(async move |this, cx| {
            while let Some(finding) = search.next().await {
                let heard = this.update(cx, |this, cx| this.heard(finding, cx));
                if heard.is_err() {
                    return;
                }
            }
            // The view may be gone by now.
            let _ = this.update(cx, |this, cx| {
                if matches!(this.state, State::Looking(_)) {
                    this.state = State::Stopped;
                    cx.notify();
                }
            });
        });
    }

    pub(super) fn heard(&mut self, finding: Finding, cx: &mut Context<Self>) {
        self.state = match finding {
            Finding::Found { mut copies, left_out } => {
                copies.iter_mut().for_each(|copies| copies.choose(self.keep));
                self.set_copies(copies);
                State::Ready(left_out)
            }
            going => State::Looking(Some(going)),
        };
        cx.notify();
    }

    pub(super) fn set_copies(&mut self, copies: Vec<Copies>) {
        self.copies = copies;
        self.count();
        self.lines.clear();
        for (group, copies) in self.copies.iter().enumerate() {
            self.lines.push(Line::Title(group));
            self.lines.extend((0..copies.files().count()).map(|file| Line::File(group, file)));
        }
        let lines = &self.lines;
        self.rows.settle(lines.len(), |at| matches!(lines[at], Line::File(..)));
    }

    fn count(&mut self) {
        self.sum = self.copies.iter().fold(Sum::default(), |sum, copies| Sum {
            going: sum.going + copies.files().filter(|(_, goes)| *goes).count(),
            freed: sum.freed + copies.freed(),
            wasted: sum.wasted + copies.wasted(),
        });
    }

    /// Leaves out what is gone after a delete, and looks again after Undo brought something back.
    pub fn work_ended(&mut self, task: &Work, cx: &mut Context<Self>) {
        match task {
            Work::Undo(_) | Work::Redo(_) if !self.copies.is_empty() => self.look(cx),
            Work::Delete { .. } | Work::DeleteCopies { .. } | Work::Move { .. } | Work::Rename { .. }
                if !self.copies.is_empty() =>
            {
                let Ok(left) = Backend::engine(cx).duplicates.still_there(self.copies.clone()) else { return };
                self._work = cx.spawn(async move |this, cx| {
                    if let Some(copies) = left.next().await {
                        // The view may be gone by now.
                        let _ = this.update(cx, |this, cx| {
                            this.set_copies(copies);
                            cx.notify();
                        });
                    }
                });
            }
            _ => {}
        }
    }

    pub(super) fn choose(&mut self, keep: Keep, cx: &mut Context<Self>) {
        self.keep = keep;
        self.copies.iter_mut().for_each(|copies| copies.choose(keep));
        self.count();
        cx.notify();
    }

    pub(super) fn toggle(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.rows.at = at;
        cx.notify();
        let Some(Line::File(group, file)) = self.lines.get(at).copied() else { return };
        let Some(goes) = self.copies[group].files().nth(file).map(|(_, goes)| goes) else { return };
        if !self.copies[group].set(file, !goes) {
            (self.run)(Command::Tell("tools.duplicates.one_stays"), window, cx);
        }
        self.count();
    }

    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.rows.focus.is_focused(window) {
            return;
        }
        let lines = &self.lines;
        if self.rows.key(event, lines.len(), |at| matches!(lines[at], Line::File(..))) {
            cx.notify();
        } else {
            match event.keystroke.key.as_str() {
                "space" => self.toggle(self.rows.at, window, cx),
                "enter" => self.show(self.rows.at, window, cx),
                _ => return,
            }
        }
        cx.stop_propagation();
    }

    /// Goes to the file in its folder.
    pub(super) fn show(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Line::File(group, file)) = self.lines.get(at)
            && let Some((file, _)) = self.copies[*group].files().nth(*file)
        {
            (self.run)(Command::Reveal(file.path.clone()), window, cx);
        }
    }

    pub(super) fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let copies = self.copies.iter().filter_map(Copies::to_remove).collect();
        (self.run)(Command::Work(FileWork::DeleteCopies(copies)), window, cx);
    }
}
