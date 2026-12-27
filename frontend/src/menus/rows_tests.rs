//! Which rows each menu has. No window is needed.

use std::path::PathBuf;

use backend_core::{
    actions::{ActionId, Situation},
    navigation::Place,
};
use backend_engine::shell::Verb;

use super::{
    problem,
    rows::{Kind, Row, pinned_rows, rows},
    tests::folder_with,
};
use crate::ui::text::t;

fn labels(groups: &[Vec<Row>]) -> Vec<&'static str> {
    groups.iter().flatten().map(|row| row.label.trim_start_matches("menus.")).collect()
}

fn find<'a>(groups: &'a [Vec<Row>], label: &str) -> &'a Row {
    groups.iter().flatten().find(|row| row.label == label).unwrap()
}

#[test]
fn each_kind_of_item_has_its_own_rows() {
    let folder = Place::Folder(r"C:\a".into());
    let one = [PathBuf::from(r"C:\a\b")];
    let two = [one[0].clone(), r"C:\a\c".into()];
    let file = Kind { folder: false, verbs: vec![Verb::Edit, Verb::Print] };
    let inner = Kind { folder: true, verbs: vec![] };
    let now = folder_with(1);
    assert_eq!(
        labels(&rows(&one, &folder, &now, Some(&file))),
        "open open_with preview cut copy rename verb.edit verb.print show_in_explorer delete"
            .split(' ')
            .collect::<Vec<_>>()
    );
    assert_eq!(
        labels(&rows(&one, &folder, &now, Some(&inner))),
        [
            "open",
            "open_in_new_tab",
            "preview",
            "cut",
            "copy",
            "rename",
            "pin",
            "open_terminal",
            "open_terminal_as_admin",
            "show_in_explorer",
            "delete"
        ]
    );
    assert_eq!(
        labels(&rows(&two, &folder, &folder_with(2), None)),
        ["open", "preview", "cut", "copy", "rename", "delete"]
    );
    assert_eq!(
        labels(&rows(&[], &folder, &folder_with(0), None)),
        [
            "new_folder",
            "new_file",
            "paste",
            "undo",
            "select_all",
            "group_by_date",
            "refresh",
            "open_terminal",
            "open_terminal_as_admin",
            "show_in_explorer"
        ]
    );
    let split = Situation { is_split: true, ..now };
    assert!(labels(&rows(&one, &folder, &split, Some(&file))).contains(&"move_to_other_pane"));
    assert_eq!(
        labels(&pinned_rows(&one[0])),
        ["open", "open_in_new_tab", "open_terminal", "open_terminal_as_admin", "show_in_explorer", "unpin"]
    );
}

#[test]
fn the_recycle_bin_and_home_have_no_rows_that_make_no_sense() {
    let bin = Situation { selected: 1, in_recycle_bin: true, ..Situation::default() };
    let item = [PathBuf::from(r"C:\a")];
    let in_bin = rows(&item, &Place::RecycleBin, &bin, None);
    assert_eq!(labels(&in_bin), ["restore", "delete_forever"]);
    assert!(in_bin.iter().flatten().all(|row| row.blocked.is_none()));
    assert_eq!(labels(&rows(&[], &Place::RecycleBin, &bin, None)), ["select_all", "refresh", "empty_recycle_bin"]);
    let on_home = rows(&item, &Place::Home, &Situation::default(), None);
    assert_eq!(labels(&on_home), ["open", "open_with", "show_in_folder", "show_in_explorer"]);
    assert!(on_home.iter().flatten().all(|row| row.blocked.is_none()));
    assert!(rows(&[], &Place::Home, &Situation::default(), None).is_empty());
}

#[test]
fn blocked_rows_say_why() {
    let folder = Place::Folder(r"C:\a".into());
    let empty = rows(&[], &folder, &folder_with(0), None);
    assert_eq!(find(&empty, "menus.paste").blocked, Some("menus.why.nothing_to_paste"));
    assert_eq!(find(&empty, "menus.undo").blocked, Some("menus.why.nothing_to_undo"));
    let can_paste = Situation { can_paste: true, ..folder_with(0) };
    assert_eq!(find(&rows(&[], &folder, &can_paste, None), "menus.paste").blocked, None);
    let two = rows(&[r"C:\a\b".into(), r"C:\a\c".into()], &folder, &folder_with(2), None);
    assert_eq!(find(&two, "menus.rename").blocked, Some("menus.why.not_one_selected"));
}

#[test]
fn shortcuts_come_from_the_action_table() {
    let text = |id: ActionId| crate::ui::text::shortcut(&id.action().shortcut.unwrap());
    assert_eq!(text(ActionId::Cut), "Ctrl X");
    assert_eq!(text(ActionId::NewFolder), "Ctrl Shift N");
    assert_eq!(text(ActionId::Delete), "Del");
    assert_eq!(text(ActionId::Rename), "F2");
    assert_eq!(text(ActionId::Preview), "Space");
}

#[test]
fn every_text_is_in_the_language_file() {
    let everything = Situation { is_split: true, ..Situation::default() };
    let verbs = vec![Verb::Edit, Verb::Print, Verb::Play, Verb::SetAsWallpaper, Verb::PinToHome];
    let item = [PathBuf::from(r"C:\a")];
    let mut all = pinned_rows(&item[0]);
    for place in [Place::Home, Place::RecycleBin, Place::Folder(r"C:\".into())] {
        for folder in [true, false] {
            let kind = Kind { folder, verbs: verbs.clone() };
            all.extend(rows(&item, &place, &everything, Some(&kind)));
            all.extend(rows(&[], &place, &everything, None));
        }
    }
    let codes =
        ["not_found", "access_denied", "no_app", "clipboard_busy", "nothing_selected", "failed", "new"].map(problem);
    let others = ["menus.title", "menus.looking_for_apps", "menus.choose_app", "menus.folder_opens_here"];
    let keys = all.iter().flatten().flat_map(|row| [Some(row.label), row.blocked]).flatten();
    for key in keys.chain(codes).chain(others) {
        assert_ne!(t(key), key);
    }
}
