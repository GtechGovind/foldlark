//! Which rows each menu has. No window is needed.

use std::{path::PathBuf, rc::Rc};

use backend_core::{
    actions::{ActionId, Situation},
    items::{SortBy, SortOrder},
    navigation::Place,
};
use backend_engine::shell::{App as OtherApp, Verb};

use super::{
    Dropped, Leaves, Shown, Tools, arrange_menu, drive_menu, drop_menu,
    items::{Apps, Kind, apps_menu, menu},
    new_menu, pin_menu, problem,
    rows::{Choice, Menu, Row},
    sort_menu, tab_menu,
    tests::folder_with,
    view_menu,
};
use crate::{app::Command, ui::text::t};

fn labels(menu: &Menu) -> Vec<&'static str> {
    menu.all().map(|row| row.label.trim_start_matches("menus.")).collect()
}

fn find<'a>(menu: &'a Menu, label: &str) -> &'a Row {
    menu.all().find(|row| row.label == label).unwrap()
}

fn rows(items: &[PathBuf], place: &Place, now: &Situation, kind: Option<&Kind>) -> Menu {
    menu(items, place, now, Shown::default(), kind)
}

fn pins(at: usize, count: usize) -> Menu {
    pin_menu(&PathBuf::from(r"C:\a"), at, count, Rc::new(|_, _, _| {}))
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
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
        words(
            "cut copy rename delete open open_with preview verb.edit verb.print copy_path open_terminal
            open_terminal_as_admin show_in_explorer
            properties"
        )
    );
    assert_eq!(
        labels(&rows(&one, &folder, &now, Some(&inner))),
        words(
            "cut copy rename delete open open_in_new_tab preview pin share_folder copy_path open_terminal
            open_terminal_as_admin show_in_explorer properties"
        )
    );
    assert_eq!(
        labels(&rows(&two, &folder, &folder_with(2), None)),
        words("cut copy rename delete open preview copy_path open_terminal open_terminal_as_admin")
    );
    assert_eq!(
        labels(&rows(&[], &folder, &folder_with(0), None)),
        words(
            "new_folder new_file paste undo sort view show_hidden refresh open_terminal
            open_terminal_as_admin copy_path show_in_explorer properties"
        )
    );
    let split = Situation { is_split: true, ..now };
    assert!(labels(&rows(&one, &folder, &split, Some(&file))).contains(&"move_to_other_pane"));
    assert_eq!(labels(&pins(0, 2)), words("open open_in_new_tab move_up move_down unpin"));
    assert_eq!(
        labels(&drive_menu(&PathBuf::from(r"C:\"), Leaves::Never, Tools::None)),
        words("open open_in_new_tab open_terminal open_terminal_as_admin properties")
    );
    assert!(labels(&drive_menu(&PathBuf::from(r"E:\"), Leaves::Ejects, Tools::All)).contains(&"eject"));
}

#[test]
fn the_recycle_bin_and_home_have_no_rows_that_make_no_sense() {
    let bin = Situation { selected: 1, in_recycle_bin: true, ..Situation::default() };
    let item = [PathBuf::from(r"C:\a")];
    let in_bin = rows(&item, &Place::RecycleBin, &bin, None);
    assert_eq!(labels(&in_bin), ["restore", "delete_forever"]);
    assert!(in_bin.all().all(|row| row.blocked.is_none()));
    assert_eq!(labels(&rows(&[], &Place::RecycleBin, &bin, None)), ["select_all", "refresh", "empty_recycle_bin"]);
    let on_home = rows(&item, &Place::Home, &Situation::default(), None);
    assert_eq!(labels(&on_home), words("open open_with show_in_folder copy_path show_in_explorer properties"));
    assert!(on_home.all().all(|row| row.blocked.is_none()));
    assert!(rows(&[], &Place::Home, &Situation::default(), None).is_empty());
}

#[test]
fn check_marks_show_how_the_folder_is_shown() {
    let order = SortOrder { by: SortBy::Date, descending: true, folders_first: true };
    let shown = Shown { icons: true, order, is_grouped: true, hidden: true, details: false };
    let checked = |menu: &Menu| -> Vec<_> {
        menu.all().filter(|row| row.checked == Some(true)).map(|row| row.label.trim_start_matches("menus.")).collect()
    };
    assert_eq!(checked(&sort_menu(shown)), ["sort.date", "sort.newest_first", "group_by_date"]);
    assert_eq!(checked(&view_menu(shown)), ["view.icons"]);
    let empty = menu(&[], &Place::Folder(r"C:\a".into()), &folder_with(0), shown, None);
    assert_eq!(checked(&empty), ["show_hidden"]);
    // Turning the order around is choosing the same column again.
    let oldest = &sort_menu(shown).groups[1][0];
    assert!(matches!(oldest.choice, Choice::Ask(Command::Action(ActionId::SortByDate))));
    // What is so already does nothing.
    assert!(matches!(find(&sort_menu(shown), "menus.sort.date").choice, Choice::Nothing));
}

#[test]
fn a_pin_at_the_end_cannot_go_further() {
    let blocked = |menu: Menu| menu.all().filter(|row| row.blocked.is_some()).map(|row| row.label).collect::<Vec<_>>();
    assert_eq!(blocked(pins(0, 2)), ["menus.move_up"]);
    assert_eq!(blocked(pins(1, 2)), ["menus.move_down"]);
    assert_eq!(blocked(pins(0, 1)), ["menus.move_up", "menus.move_down"]);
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
    let app = OtherApp { name: "Notes".into(), id: "none".into() };
    let mut menus = vec![
        pins(0, 1),
        drive_menu(&item[0], Leaves::Disconnects, Tools::None),
        new_menu(),
        tab_menu(true, Rc::new(|_, _, _| {})),
        tab_menu(false, Rc::new(|_, _, _| {})),
        drop_menu(Rc::new(|_: Dropped, _, _| {})),
        apps_menu(Apps::Looking, &item[0]),
        apps_menu(Apps::NotForFolders, &item[0]),
        apps_menu(Apps::Found(vec![app], verbs.clone()), &item[0]),
    ];
    for by in [SortBy::Name, SortBy::Date, SortBy::Type, SortBy::Size] {
        let order = SortOrder { by, ..SortOrder::default() };
        menus.extend([arrange_menu(Shown { order, ..Shown::default() }), view_menu(Shown::default())]);
    }
    for place in [Place::Home, Place::RecycleBin, Place::Folder(r"C:\".into())] {
        for folder in [true, false] {
            let kind = Kind { folder, verbs: verbs.clone() };
            menus.push(rows(&item, &place, &everything, Some(&kind)));
            menus.push(rows(&[], &place, &everything, None));
        }
    }
    let codes =
        ["not_found", "access_denied", "no_app", "clipboard_busy", "nothing_selected", "failed", "new"].map(problem);
    let keys = menus.iter().flat_map(Menu::all).flat_map(|row| [Some(row.label), row.blocked]).flatten();
    for key in keys.chain(codes).chain(["menus.title"]).filter(|key| !key.is_empty()) {
        assert_ne!(t(key), key);
    }
}

#[test]
fn only_drives_with_files_of_their_own_have_tools_and_that_of_windows_is_not_formatted() {
    let tools = |root: &str, tools| {
        let all = labels(&drive_menu(&PathBuf::from(root), Leaves::Never, tools));
        all.into_iter().filter(|label| label.starts_with("drive.")).collect::<Vec<_>>()
    };
    assert_eq!(
        tools(r"Q:\", Tools::All),
        ["drive.space", "drive.clean", "drive.optimise", "drive.check", "drive.bitlocker", "drive.format"]
    );
    assert!(tools(r"Q:\", Tools::AllAndLock).contains(&"drive.lock"));
    assert_eq!(tools(r"Q:\", Tools::Unlock), ["drive.unlock", "drive.bitlocker"]);
    assert!(tools(r"Q:\", Tools::None).is_empty());
    let own = format!(r"{}\", std::env::var("SystemDrive").unwrap());
    let own = tools(&own, Tools::AllAndLock);
    assert!(!own.contains(&"drive.format") && !own.contains(&"drive.lock"));
}
