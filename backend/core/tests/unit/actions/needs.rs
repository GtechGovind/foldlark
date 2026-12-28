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
            Needs::FilesHere => now.in_list = true,
            Needs::OtherFolder => now.other_in_folder = true,
            _ => now.is_split = true,
        }
    }
    assert_eq!(reasons, ["not_split", "not_a_folder", "nothing_selected", "not_in_folder"]);
    assert_eq!(ActionId::Rename.action().blocked_by(&now), None);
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
fn an_open_archive_allows_only_what_works_in_it() {
    let open = Situation { in_folder: true, in_archive: true, can_paste: true, ..Situation::default() };
    let selected = Situation { selected: 2, ..open };
    let read_only = Situation { is_read_only: true, ..selected };
    let need = |action: ActionId, now: &Situation| action.action().blocked_by(now);
    for action in [ActionId::Cut, ActionId::OpenWith, ActionId::OpenTerminal, ActionId::ShowProperties] {
        assert_eq!(need(action, &selected), Some(Needs::OnDisk), "{action:?}");
    }
    for action in [ActionId::Delete, ActionId::Paste, ActionId::NewFolder] {
        assert_eq!((need(action, &selected), need(action, &read_only)), (None, Some(Needs::CanChange)), "{action:?}");
    }
    // These open the files themselves, and a list would have to be written beside them.
    for action in [ActionId::Checksums, ActionId::PutOnShelf, ActionId::CopyPathLinux, ActionId::SaveListAsText] {
        assert_eq!(need(action, &selected), Some(Needs::OnDisk), "{action:?}");
    }
    assert_eq!((need(ActionId::Rename, &selected), need(ActionId::Rename, &read_only)), (None, Some(Needs::CanChange)));
    assert_eq!(need(ActionId::JoinParts, &Situation { in_archive: false, ..selected }), Some(Needs::OneItem));
    // With nothing selected it is about the open archive.
    assert_eq!(need(ActionId::ExtractSmart, &open), None);
    assert_eq!(need(ActionId::ExtractSmart, &selected), Some(Needs::Archives));
    for action in [ActionId::Copy, ActionId::ExtractHere, ActionId::ExtractTo] {
        assert_eq!(need(action, &read_only), None, "{action:?}");
    }
    let folder = Situation { selected: 1, in_folder: true, ..Situation::default() };
    assert_eq!(need(ActionId::ExtractHere, &folder), Some(Needs::Packed));
    assert_eq!(need(ActionId::ExtractHere, &Situation { only_archives: true, ..folder }), None);
}

#[test]
fn a_private_window_keeps_no_workspace() {
    let private = Situation { is_private: true, ..Situation::default() };
    assert_eq!(ActionId::SaveWorkspace.action().blocked_by(&private), Some(Needs::Kept));
    assert_eq!(ActionId::SaveWorkspace.action().blocked_by(&Situation::default()), None);
}

#[test]
fn every_action_can_run_somewhere() {
    let folder = Situation {
        selected: 1,
        in_folder: true,
        in_list: false,
        on_server: false,
        in_recycle_bin: false,
        in_cloud: true,
        can_paste: true,
        can_paste_special: true,
        can_go_back: true,
        can_go_forward: true,
        can_go_up: true,
        is_split: true,
        other_in_folder: true,
        can_undo: true,
        can_redo: true,
        can_reopen: true,
        pins: 9,
        can_bring_back: true,
        in_workspace: true,
        in_archive: false,
        is_read_only: false,
        only_archives: true,
        two_folders: false,
        is_private: false,
    };
    let bin = Situation { in_folder: false, in_recycle_bin: true, ..folder };
    // A tag has files, but no folder that something new could go into.
    let list = Situation { in_folder: false, in_list: true, ..folder };
    assert_eq!(ActionId::Delete.action().blocked_by(&list), None);
    assert_eq!(ActionId::Paste.action().blocked_by(&list), Some(Needs::Folder));
    for action in ACTIONS {
        let blocked = action.blocked_by(&folder).and(action.blocked_by(&bin));
        assert_eq!(blocked, None, "{:?}", action.id);
    }
    // Other programs cannot see what is on a server.
    let server = Situation { on_server: true, ..folder };
    let on_server = |id: ActionId| id.action().blocked_by(&server);
    assert_eq!(on_server(ActionId::OpenTerminal), Some(Needs::OnThisPc));
    for id in [ActionId::Checksums, ActionId::PrintList, ActionId::FolderRules, ActionId::PutOnShelf] {
        assert_eq!(on_server(id), Some(Needs::OnThisPc), "{id:?}");
    }
    assert_eq!((on_server(ActionId::NewFolder), on_server(ActionId::Rename)), (None, None));
}

#[test]
fn comparing_needs_two_items_or_a_folder_on_both_sides() {
    let compare = ActionId::Compare.action();
    let mut now = Situation { in_folder: true, selected: 1, ..Situation::default() };
    assert_eq!(compare.blocked_by(&now), Some(Needs::Two));
    now.selected = 2;
    assert_eq!(compare.blocked_by(&now), None);
    (now.selected, now.other_in_folder) = (0, true);
    assert_eq!(compare.blocked_by(&now), None);
}
