//! What the tests of the pages look at.

use gpui::Entity;

use super::*;
use crate::tools::Checksums;

impl MainWindow {
    pub(crate) fn batch_rename(&self) -> Option<Entity<BatchRename>> {
        self.tool().and_then(|tool| if let Tool::Rename(page) = tool { Some(page.clone()) } else { None })
    }

    pub(crate) fn checksums(&self) -> Option<Entity<Checksums>> {
        self.tool().and_then(|tool| if let Tool::Checksums(page) = tool { Some(page.clone()) } else { None })
    }

    pub(crate) fn can_undo(&self, cx: &Context<Self>) -> bool {
        self.situation(false, cx).can_undo
    }
}
