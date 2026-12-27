//! When an action may run, and the reason when it may not.

/// What an action needs. Its code tells the user why the action is greyed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// At least one selected item.
    Selection,
    /// Exactly one selected item.
    OneItem,
    /// A real folder on screen, not Home or the Recycle Bin.
    Folder,
    RecycleBin,
    /// Files on the clipboard.
    Clipboard,
    Back,
    Forward,
    Up,
    OtherPane,
    /// A real folder in the other pane, to copy or move to.
    OtherFolder,
    Undo,
    Redo,
}

/// What is true in the active pane right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
    pub selected: usize,
    pub in_folder: bool,
    pub in_recycle_bin: bool,
    pub can_paste: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub can_go_up: bool,
    pub is_split: bool,
    /// The other pane shows a real folder, not Home or the Recycle Bin.
    pub other_in_folder: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

impl Needs {
    /// Whether this is true now.
    pub fn is_met(self, now: &Situation) -> bool {
        match self {
            Self::Selection => now.selected > 0,
            Self::OneItem => now.selected == 1,
            Self::Folder => now.in_folder,
            Self::RecycleBin => now.in_recycle_bin,
            Self::Clipboard => now.can_paste,
            Self::Back => now.can_go_back,
            Self::Forward => now.can_go_forward,
            Self::Up => now.can_go_up,
            Self::OtherPane => now.is_split,
            Self::OtherFolder => now.other_in_folder,
            Self::Undo => now.can_undo,
            Self::Redo => now.can_redo,
        }
    }

    /// A short fixed reason for logs and for the text beside a greyed-out action.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Selection => "nothing_selected",
            Self::OneItem => "not_one_selected",
            Self::Folder => "not_in_folder",
            Self::RecycleBin => "not_in_recycle_bin",
            Self::Clipboard => "nothing_to_paste",
            Self::Back => "nothing_behind",
            Self::Forward => "nothing_ahead",
            Self::Up => "at_the_top",
            Self::OtherPane => "not_split",
            Self::OtherFolder => "not_a_folder",
            Self::Undo => "nothing_to_undo",
            Self::Redo => "nothing_to_redo",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ACTIONS, ActionId};
    use super::*;

    #[test]
    fn a_blocked_action_says_the_first_reason() {
        let mut now = Situation::default();
        let move_over = ActionId::MoveToOtherPane.action();
        let mut reasons = Vec::new();
        while let Some(need) = move_over.blocked_by(&now) {
            reasons.push(need.code());
            match need {
                Needs::Selection => now.selected = 3,
                Needs::Folder => now.in_folder = true,
                Needs::OtherFolder => now.other_in_folder = true,
                _ => now.is_split = true,
            }
        }
        assert_eq!(reasons, ["not_split", "not_a_folder", "nothing_selected", "not_in_folder"]);
        assert_eq!(ActionId::Rename.action().blocked_by(&now), Some(Needs::OneItem));
        assert_eq!(ActionId::NewTab.action().blocked_by(&Situation::default()), None);
    }

    #[test]
    fn every_action_can_run_somewhere() {
        let folder = Situation {
            selected: 1,
            in_folder: true,
            in_recycle_bin: false,
            can_paste: true,
            can_go_back: true,
            can_go_forward: true,
            can_go_up: true,
            is_split: true,
            other_in_folder: true,
            can_undo: true,
            can_redo: true,
        };
        let bin = Situation { in_folder: false, in_recycle_bin: true, ..folder };
        for action in ACTIONS {
            let blocked = action.blocked_by(&folder).and(action.blocked_by(&bin));
            assert_eq!(blocked, None, "{:?}", action.id);
        }
    }
}
