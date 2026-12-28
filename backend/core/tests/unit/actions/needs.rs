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
        on_server: false,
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
    // Other programs cannot see what is on a server.
    let server = Situation { on_server: true, ..folder };
    let on_server = |id: ActionId| id.action().blocked_by(&server);
    assert_eq!(on_server(ActionId::OpenTerminal), Some(Needs::OnThisPc));
    assert_eq!(on_server(ActionId::NewFolder), None);
}
