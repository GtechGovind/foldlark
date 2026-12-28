//! What the tests of the pages look at.

use gpui::Entity;

use super::*;
use crate::tools::{Checksums, OwnCommands, Pictures, RulesPage};

impl MainWindow {
    pub(crate) fn batch_rename(&self) -> Option<Entity<BatchRename>> {
        self.cover().and_then(|tool| if let CoverPage::Rename(page) = tool { Some(page.clone()) } else { None })
    }

    pub(crate) fn checksums(&self) -> Option<Entity<Checksums>> {
        self.cover().and_then(|tool| if let CoverPage::Checksums(page) = tool { Some(page.clone()) } else { None })
    }

    pub(crate) fn pictures(&self) -> Option<Entity<Pictures>> {
        self.cover().and_then(|tool| if let CoverPage::Pictures(page) = tool { Some(page.clone()) } else { None })
    }

    pub(crate) fn own_commands(&self) -> Option<Entity<OwnCommands>> {
        self.cover().and_then(|tool| if let CoverPage::OwnCommands(page) = tool { Some(page.clone()) } else { None })
    }

    pub(crate) fn folder_rules(&self) -> Option<Entity<RulesPage>> {
        self.cover().and_then(|tool| if let CoverPage::Rules(page) = tool { Some(page.clone()) } else { None })
    }

    pub(crate) fn can_undo(&self, cx: &Context<Self>) -> bool {
        self.situation(false, cx).can_undo
    }
}
