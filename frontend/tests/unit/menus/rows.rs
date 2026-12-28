//! Which rows each menu has. No window is needed.

use std::{path::PathBuf, rc::Rc};

use backend_core::{
    actions::{ActionId, Situation},
    items::{Kind as FileKind, SortBy, SortOrder},
    navigation::{Place, remote_path},
    settings::{Applies, ViewAs, ViewSource},
};
use backend_engine::shell::{App as OtherApp, Verb};

use super::{
    Dropped, Shown, arrange_menu, drive_menu, drop_menu, groups,
    items::{Apps, Kind, apps_menu, menu},
    new_menu, pin_group_menu, pin_menu, problem,
    rows::{Choice, Menu, Row},
    server_menu, sort_menu, tab_menu,
    tests::folder_with,
    view_menu,
};
use crate::{
    app::{Command, FileWork},
    ui::text::t,
};

fn labels(menu: &Menu) -> Vec<&'static str> {
    menu.all().map(|row| row.label.trim_start_matches("menus.")).collect()
}

fn find<'a>(menu: &'a Menu, label: &str) -> &'a Row {
    menu.all().find(|row| row.label == label).unwrap()
}

fn rows(items: &[PathBuf], place: &Place, now: &Situation, kind: Option<&Kind>) -> Menu {
    menu(items, place, now, &Shown::default(), kind)
}

fn pins(at: usize, count: usize) -> Menu {
    pin_menu(
        &PathBuf::from(r"C:\a"),
        at,
        count,
        Rc::new(|_, _, _| {}),
        groups(vec!["Work".into()], None, Rc::new(|_, _, _| {})),
    )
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
            "cut copy rename delete open open_with preview make_archive copy_to move_to folder_from_selection make_link verb.edit verb.print share send_to copy_path copy_path_as put_on_shelf checksums open_terminal
            open_terminal_as_admin show_in_explorer older_versions check_for_viruses properties"
        )
    );
    assert_eq!(
        labels(&rows(&one, &folder, &now, Some(&inner))),
        words(
            "cut copy rename delete open open_in_new_tab preview pin make_archive copy_to move_to folder_from_selection make_link share send_to copy_path copy_path_as put_on_shelf checksums open_terminal
            open_terminal_as_admin show_in_explorer older_versions check_for_viruses properties"
        )
    );
    assert_eq!(
        labels(&rows(&two, &folder, &folder_with(2), None)),
        words(
            "cut copy rename delete open preview make_archive copy_to move_to folder_from_selection make_link share send_to copy_path copy_path_as put_on_shelf checksums open_terminal open_terminal_as_admin
            check_for_viruses properties"
        )
    );
    assert_eq!(
        labels(&rows(&[], &folder, &folder_with(0), None)),
        words(
            "new_folder new_file paste paste_special undo sort view select_matching show_hidden refresh open_terminal open_terminal_as_admin copy_path copy_path_as show_in_explorer properties"
        )
    );
    let split = Situation { is_split: true, ..now };
    assert!(labels(&rows(&one, &folder, &split, Some(&file))).contains(&"move_to_other_pane"));
    assert_eq!(labels(&pins(0, 2)), words("open open_in_new_tab move_up move_down pin.group unpin"));
    assert_eq!(
        labels(&drive_menu(&PathBuf::from(r"C:\"))),
        words("open open_in_new_tab open_terminal open_terminal_as_admin properties")
    );
}

#[test]
fn an_archive_can_be_extracted_and_an_open_one_has_only_rows_that_work() {
    let folder = Place::Folder(r"C:\a".into());
    let archive = [PathBuf::from(r"C:\a\old.zip")];
    let file = Kind { folder: false, verbs: vec![] };
    let now = Situation { only_archives: true, ..folder_with(1) };
    let closed = rows(&archive, &folder, &now, Some(&file));
    assert_eq!(
        labels(&closed),
        words(
            "cut copy rename delete open open_in_new_tab open_with preview extract make_archive test_archive copy_to move_to folder_from_selection make_link share send_to copy_path copy_path_as put_on_shelf checksums open_terminal open_terminal_as_admin show_in_explorer older_versions check_for_viruses properties"
        )
    );
    let ways = find(&closed, "menus.extract").sub.as_ref().unwrap();
    assert_eq!(labels(ways), words("extract.here extract.to_folder extract.smart extract.to"));
    assert_eq!(find(ways, "menus.extract.to_folder").name.as_ref().unwrap(), "Extract to \"old\"");
    assert!(ways.all().all(|row| row.blocked.is_none()));

    let open = Place::Folder(archive[0].clone());
    let inside = [archive[0].join("one.txt")];
    let now = Situation { in_archive: true, is_read_only: true, ..folder_with(1) };
    let packed = rows(&inside, &open, &now, None);
    assert_eq!(labels(&packed), words("cut copy rename delete open preview extract.selected extract.to copy_path"));
    let blocked: Vec<_> = packed.all().filter_map(|row| row.blocked).collect();
    assert_eq!(blocked, ["menus.why.in_archive", "menus.why.read_only", "menus.why.read_only"]);
    let empty = rows(&[], &open, &Situation { selected: 0, ..now }, None);
    assert_eq!(
        labels(&empty),
        words(
            "new_folder new_file paste paste_special undo sort view select_matching show_hidden refresh extract test_archive copy_path"
        )
    );
    assert!(find(&empty, "menus.extract").sub.as_ref().unwrap().all().all(|row| row.blocked.is_none()));
}

#[test]
fn what_is_on_a_server_has_no_rows_of_other_programs() {
    let folder = remote_path("Office", "docs");
    let one = [folder.join("a.txt")];
    let place = Place::Folder(folder);
    let now = Situation { on_server: true, ..folder_with(1) };
    let kind = |folder| Kind { folder, verbs: vec![] };
    assert_eq!(
        labels(&rows(&one, &place, &now, Some(&kind(false)))),
        words("cut copy rename delete open preview copy_to move_to copy_path")
    );
    assert_eq!(
        labels(&rows(&one, &place, &now, Some(&kind(true)))),
        words("cut copy rename delete open open_in_new_tab preview pin copy_to move_to copy_path")
    );
    let empty = rows(&[], &place, &Situation { on_server: true, ..folder_with(0) }, None);
    assert_eq!(
        labels(&empty),
        words("new_folder new_file paste paste_special undo sort view select_matching show_hidden refresh copy_path")
    );
    assert_eq!(labels(&server_menu("Office")), words("open open_in_new_tab server.change server.remove"));
}

#[test]
fn the_bin_of_one_drive_can_be_emptied_when_there_are_several() {
    let bin = Situation { in_recycle_bin: true, ..Situation::default() };
    let drive = |name: &str, root: &str| (name.to_owned().into(), PathBuf::from(root));
    let shown = |bin_drives| Shown { bin_drives, ..Shown::default() };
    let one = menu(&[], &Place::RecycleBin, &bin, &shown(vec![drive("Windows (C:)", r"C:\")]), None);
    assert_eq!(labels(&one), ["select_all", "refresh", "empty_recycle_bin"]);
    let both = shown(vec![drive("Windows (C:)", r"C:\"), drive("Work (D:)", r"D:\")]);
    let both = menu(&[], &Place::RecycleBin, &bin, &both, None);
    let row = both.row(3).unwrap();
    assert_eq!(row.name.as_ref().unwrap(), "Empty only Work (D:)");
    let Choice::Ask(Command::Work(FileWork::EmptyRecycleBin(Some(root)))) = &row.choice else { panic!() };
    assert_eq!(root, &PathBuf::from(r"D:\"));
    assert_eq!(labels(&both)[2..], ["empty_drive", "empty_drive", "empty_recycle_bin"]);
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
    assert_eq!(
        labels(&on_home),
        words(
            "open open_with show_in_folder share send_to copy_path copy_path_as show_in_explorer older_versions check_for_viruses properties"
        )
    );
    assert!(on_home.all().all(|row| row.blocked.is_none()));
    assert!(rows(&[], &Place::Home, &Situation::default(), None).is_empty());
}

#[test]
fn check_marks_show_how_the_folder_is_shown() {
    let order = SortOrder { by: SortBy::Date, descending: true, ..SortOrder::default() };
    let shown = Shown { view_as: ViewAs::Icons, order, group: Some(SortBy::Date), hidden: true, ..Shown::default() };
    let checked = |menu: &Menu| -> Vec<_> {
        menu.all().filter(|row| row.checked == Some(true)).map(|row| row.label.trim_start_matches("menus.")).collect()
    };
    assert_eq!(checked(&sort_menu(&shown)), ["sort.date", "sort.newest_first", "sort.folders_first"]);
    let group = sort_menu(&shown).all().find_map(|row| row.sub.clone()).unwrap();
    assert_eq!(checked(&group), ["sort.date"]);
    assert_eq!(checked(&view_menu(&shown)), ["view.icons"]);
    let empty = menu(&[], &Place::Folder(r"C:\a".into()), &folder_with(0), &shown, None);
    assert_eq!(checked(&empty), ["show_hidden"]);
    // Turning the order around is choosing the same column again.
    let oldest = &sort_menu(&shown).groups[1][0];
    assert!(matches!(oldest.choice, Choice::Ask(Command::Action(ActionId::SortByDate))));
    // What is so already does nothing.
    assert!(matches!(find(&sort_menu(&shown), "menus.sort.date").choice, Choice::Nothing));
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
    assert_eq!(find(&two, "menus.rename").blocked, None);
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
        drive_menu(&item[0]),
        pin_group_menu(Rc::new(|_, _, _| {})),
        groups(vec!["Work".into()], Some("Work".into()), Rc::new(|_, _, _| {})),
        new_menu(),
        tab_menu(true, &Situation::default(), Rc::new(|_, _, _| {})),
        tab_menu(false, &Situation::default(), Rc::new(|_, _, _| {})),
        drop_menu(Rc::new(|_: Dropped, _, _| {}), true, true),
        apps_menu(Apps::Looking, &item[0]),
        apps_menu(Apps::NotForFolders, &item[0]),
        apps_menu(Apps::Found(vec![app], verbs.clone()), &item[0]),
    ];
    for by in [SortBy::Name, SortBy::Date, SortBy::Type, SortBy::Size] {
        let order = SortOrder { by, ..SortOrder::default() };
        menus.extend([arrange_menu(&Shown { order, ..Shown::default() }), view_menu(&Shown::default())]);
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
fn the_view_menu_says_where_the_view_comes_from() {
    let row = |source, content| {
        let shown = Shown { source, content, ..Shown::default() };
        view_menu(&shown).groups.last().unwrap()[0].clone()
    };
    let title = |row: &Row| row.name.clone().unwrap_or_else(|| t(row.label).into()).to_string();
    let last = |row: &Row| row.sub.as_ref().unwrap().groups.last().unwrap()[0].clone();
    let usual = row(ViewSource::Usual, None);
    assert_eq!((title(&usual).as_str(), usual.sub.as_ref().unwrap().groups[0].len()), ("View as in all folders", 2));
    assert!(last(&usual).blocked.is_some());
    let own = row(ViewSource::Own, Some(FileKind::Image));
    assert_eq!((title(&own).as_str(), title(&last(&own)).as_str()), ("View as you left it", "Forget this view"));
    assert_eq!(title(&own.sub.unwrap().groups[0][1]), "Use for all folders with Pictures");
    let path = row(ViewSource::Rule(Applies::Path(r"D:\Photos".into())), None);
    assert_eq!((title(&path).as_str(), title(&last(&path)).as_str()), (r"View from D:\Photos", "Remove this rule"));
    assert!(last(&path).blocked.is_none());
    assert_eq!(title(&row(ViewSource::Rule(Applies::Content(FileKind::Video)), None)), "View for Videos");
}
