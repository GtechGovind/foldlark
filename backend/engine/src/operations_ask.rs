//! The open questions of a copy or move.

use std::path::Path;

use backend_core::operations::conflicts::{Conflict, Conflicts, Decision};

use super::{Event, Question, Reply, talk::Talk};

/// The open questions, and what was decided but not done yet.
pub struct Ask {
    pub conflicts: Conflicts,
    pub decided: Vec<(Conflict, Decision)>,
    /// The first question is on the screen.
    pub shown: bool,
    pub has_bin: fn(&Path) -> bool,
}

impl Ask {
    /// Takes answers that are here, and shows the next question.
    pub fn poll(&mut self, talk: &Talk) {
        while let Some(reply) = talk.reply_now() {
            self.take(reply);
        }
        if let (false, Some(conflict)) = (self.shown, self.conflicts.question()) {
            self.shown = true;
            let for_good = !(self.has_bin)(&conflict.to);
            let (conflict, waiting) = (conflict.clone(), self.conflicts.waiting());
            talk.tell(Event::Ask(Question::Conflict { conflict, waiting, for_good }));
        }
    }

    pub fn take(&mut self, reply: Reply) {
        if let (Reply::Conflict { answer, same_for_the_rest }, true) = (reply, self.shown) {
            self.decided.extend(self.conflicts.answer(answer, same_for_the_rest));
            self.shown = false;
        }
    }
}
