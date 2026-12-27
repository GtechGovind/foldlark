//! What the tests of the pages look at.

use super::*;

impl MainWindow {
    pub(crate) fn batch_rename(&self) -> Option<Entity<BatchRename>> {
        self.tool().cloned()
    }

    pub(crate) fn can_undo(&self, cx: &Context<Self>) -> bool {
        self.situation(false, cx).can_undo
    }
}
