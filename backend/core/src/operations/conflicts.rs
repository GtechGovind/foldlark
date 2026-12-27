//! What to do when the target already has an item of the same name.
//!
//! A question waits here while other files go on. A question without an answer changes nothing.

use super::{Stamp, Step, paths};
use crate::{
    items::{ItemKind, ItemPath},
    logs::{self, events},
};
use std::{collections::VecDeque, path::Path, time::Duration};

/// USB drives round dates to 2 seconds, so a smaller difference is not "newer".
const DATE_STEP: Duration = Duration::from_secs(2);

/// Two items that want the same place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub from: ItemPath,
    pub to: ItemPath,
    /// How the item at `from` looks.
    pub incoming: Stamp,
    /// How the item at `to` looks.
    pub existing: Stamp,
}

/// What the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Replace,
    KeepBoth,
    Skip,
    /// Replace only when the incoming file is newer.
    NewerOnly,
}

/// What happens to one conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Replace,
    KeepBoth,
    Skip,
    /// Both files have the same content. Skipped, and the user is told.
    SkipIdentical,
    /// Two folders: go on with what is inside, one by one.
    Merge,
}

/// The open questions of one copy or move.
#[derive(Debug)]
pub struct Conflicts {
    moving: bool,
    waiting: VecDeque<Conflict>,
    rest: Option<Answer>,
}

impl Conflicts {
    /// `moving` is true for a move and false for a copy.
    pub fn new(moving: bool) -> Self {
        Self { moving, waiting: VecDeque::new(), rest: None }
    }

    /// Reports a conflict. `None` means the user is asked, so go on with other files.
    ///
    /// `identical` means the contents were compared and are the same. Comparing is only needed for files of equal size.
    pub fn found(&mut self, conflict: Conflict, identical: bool) -> Option<Decision> {
        if paths::is_same(&conflict.from, &conflict.to) {
            return Some(if self.moving { Decision::Skip } else { Decision::KeepBoth });
        }
        if conflict.incoming.kind == ItemKind::Folder && conflict.existing.kind == ItemKind::Folder {
            return Some(Decision::Merge);
        }
        if identical {
            return Some(Decision::SkipIdentical);
        }
        if let Some(answer) = self.rest.filter(|answer| fits_without_asking(*answer, &conflict)) {
            return Some(decide(answer, &conflict));
        }
        logs::note(events::OPERATION_CONFLICT_ASKED);
        self.waiting.push_back(conflict);
        None
    }

    /// The question to show now.
    pub fn question(&self) -> Option<&Conflict> {
        self.waiting.front()
    }

    /// How many questions wait.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Answers the question that shows, and all others when `same_for_the_rest`. Returns what to do now.
    pub fn answer(&mut self, answer: Answer, same_for_the_rest: bool) -> Vec<(Conflict, Decision)> {
        let Some(first) = self.waiting.pop_front() else {
            return Vec::new();
        };
        logs::note(events::OPERATION_CONFLICT_ANSWERED);
        let mut decided = vec![(decide(answer, &first), first)];
        if same_for_the_rest {
            self.rest = Some(answer);
            for conflict in std::mem::take(&mut self.waiting) {
                if fits_without_asking(answer, &conflict) {
                    decided.push((decide(answer, &conflict), conflict));
                } else {
                    self.waiting.push_back(conflict);
                }
            }
        }
        decided.into_iter().map(|(decision, conflict)| (conflict, decision)).collect()
    }

    /// The steps that carry out a decision.
    ///
    /// `free` is a free path next to `to`, from [`super::names::keep_both_name`]. `has_bin` is whether `to` can go to a Recycle Bin.
    pub fn steps(&self, conflict: &Conflict, decision: Decision, free: &Path, has_bin: bool) -> Vec<Step> {
        let bring = |to: &Path, replace| {
            let (from, to) = (conflict.from.clone(), to.to_owned());
            if self.moving { Step::Move { from, to, replace } } else { Step::Copy { from, to, replace } }
        };
        match decision {
            Decision::Skip | Decision::SkipIdentical | Decision::Merge => Vec::new(),
            Decision::KeepBoth => vec![bring(free, false)],
            // The old file leaves only when the new one is complete. Cut off in between, the user has both.
            Decision::Replace if has_bin => vec![
                bring(free, false),
                Step::Recycle { path: conflict.to.clone() },
                Step::Rename { from: free.to_owned(), to: conflict.to.clone() },
            ],
            Decision::Replace => vec![bring(&conflict.to, true)],
        }
    }
}

/// "The same for the rest" never lets a file replace a whole folder, or a folder a file. That is asked each time.
fn fits_without_asking(answer: Answer, conflict: &Conflict) -> bool {
    conflict.incoming.kind == conflict.existing.kind || matches!(answer, Answer::KeepBoth | Answer::Skip)
}

fn decide(answer: Answer, conflict: &Conflict) -> Decision {
    match answer {
        Answer::KeepBoth => Decision::KeepBoth,
        Answer::Skip => Decision::Skip,
        Answer::NewerOnly if !is_newer(conflict) => Decision::Skip,
        // Replacing a folder with something inside it would remove that too.
        _ if paths::is_inside(&conflict.from, &conflict.to) => Decision::KeepBoth,
        Answer::Replace | Answer::NewerOnly => Decision::Replace,
    }
}

/// An unknown date is never newer, so nothing is replaced on a guess.
fn is_newer(conflict: &Conflict) -> bool {
    match (conflict.incoming.modified, conflict.existing.modified) {
        (Some(incoming), Some(existing)) => incoming.duration_since(existing).is_ok_and(|by| by >= DATE_STEP),
        _ => false,
    }
}
