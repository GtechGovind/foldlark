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
            Needs::Folder | Needs::FilesHere => now.in_folder = true,
            Needs::OtherFolder => now.other_in_folder = true,
            _ => now.is_split = true,
        }
    }
    assert_eq!(reasons, ["not_split", "not_a_folder", "nothing_selected", "not_in_folder"]);
    assert_eq!(ActionId::Rename.action().blocked_by(&now), Some(Needs::OneItem));
    assert_eq!(ActionId::NewTab.action().blocked_by(&Situation::default()), None);
}

#[test]
fn a_list_of_photos_lets_files_be_used_but_takes_none_in() {
    let now = Situation { selected: 1, in_list: true, can_paste: true, ..Situation::default() };
    for free in [ActionId::Copy, ActionId::Cut, ActionId::Rename, ActionId::Delete, ActionId::ShowProperties] {
        assert_eq!(free.action().blocked_by(&now), None, "{free:?}");
    }
    for blocked in [ActionId::Paste, ActionId::NewFolder] {
        assert_eq!(blocked.action().blocked_by(&now), Some(Needs::Folder), "{blocked:?}");
    }
}

#[test]
fn every_action_can_run_somewhere() {
    let folder = Situation {
        selected: 1,
        in_folder: true,
        in_list: false,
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
