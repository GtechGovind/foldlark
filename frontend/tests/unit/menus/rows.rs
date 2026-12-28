//! Which rows each menu has. No window is needed.

use std::{path::PathBuf, rc::Rc};

use backend_core::{
    actions::{ActionId, Situation},
    items::{Kind as FileKind, SortBy, SortOrder},
    navigation::{Place, remote_path},
    organise::{ListId, Listed},
    settings::{Applies, ViewAs, ViewSource},
};
use backend_engine::shell::{App as OtherApp, Verb};

use gpui::SharedString;

use super::{
    Dropped, Leaves, Shown, Tools, arrange_menu, drive_menu, drop_menu, groups,
    items::{Apps, Kind, apps_menu, levels},
    levels::{Levels, MORE, NOTHING, OTHERS, TOOLS, WAITING},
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

fn rows(items: &[PathBuf], place: &Place, now: &Situation, kind: Option<&Kind>) -> Levels {
    levels(items, place, now, &Shown::default(), kind)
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

/// The first level, and the rows of "More".
fn both(levels: &Levels) -> [Vec<&'static str>; 2] {
    let more = levels.more.iter().flatten();
    [labels(&levels.first), more.map(|row| row.label.trim_start_matches("menus.")).collect()]
}

#[test]
fn each_kind_of_item_has_its_own_rows() {
    let folder = Place::Folder(r"C:\a".into());
    let one = [PathBuf::from(r"C:\a\b")];
    let two = [one[0].clone(), r"C:\a\c".into()];
    let file = Kind { folder: false, verbs: vec![Verb::Edit, Verb::Print] };
    let inner = Kind { folder: true, verbs: vec![] };
    let now = folder_with(1);
    let more = words(
        "copy_to move_to folder_from_selection make_link put_on_shelf checksums older_versions check_for_viruses
        open_in_editor open_terminal_as_admin show_in_explorer copy_path_as",
    );
    let others = rows(&one, &folder, &now, Some(&file)).others.unwrap();
    assert_eq!(labels(&Menu::new(vec![others])), ["verb.edit", "verb.print"]);
    let mounted = Kind { folder: false, verbs: vec![Verb::Mount] };
    assert!(both(&rows(&one, &folder, &now, Some(&mounted)))[0].contains(&"mount"));
    let mut of_folder = more.clone();
    of_folder.insert(8, "share_folder");
    assert_eq!(
        both(&rows(&one, &folder, &now, Some(&file))),
        [
            words(
                "cut copy rename delete open open_with preview make_archive share send_to copy_path
                open_terminal properties"
            ),
            more.clone()
        ]
    );
    assert_eq!(
        both(&rows(&one, &folder, &now, Some(&inner))),
        [
            words(
                "cut copy rename delete open open_in_new_tab preview pin make_archive share send_to copy_path
                open_terminal properties"
            ),
            of_folder
        ]
    );
    let cloud = both(&rows(&one, &folder, &Situation { in_cloud: true, ..now }, Some(&file)));
    assert!(cloud[0].contains(&"keep_here") && cloud[1].contains(&"free_space"));
    assert_eq!(cloud[1].last(), Some(&"cloud_service"));
    assert_eq!(
        both(&rows(&two, &folder, &folder_with(2), None)),
        [
            words("cut copy rename delete open preview make_archive share send_to copy_path open_terminal properties"),
            words(
                "copy_to move_to folder_from_selection make_link put_on_shelf checksums compare check_for_viruses
                open_in_editor open_terminal_as_admin copy_path_as"
            )
        ]
    );
    assert_eq!(
        both(&rows(&[], &folder, &folder_with(0), None)),
        [
            words("new_folder new_file paste undo sort view show_hidden refresh open_terminal properties"),
            words(
                "paste_special select_matching find_duplicates open_in_editor folder_rules copy_path
                open_terminal_as_admin show_in_explorer copy_path_as"
            )
        ]
    );
    let beside = Situation { is_split: true, other_in_folder: true, ..folder_with(0) };
    let [_, more] = both(&rows(&[], &folder, &beside, None));
    assert!(more.contains(&"compare") && more.contains(&"sync_folders"));
    let two_folders = Situation { two_folders: true, ..folder_with(2) };
    assert!(both(&rows(&two, &folder, &two_folders, None))[1].contains(&"sync_folders"));
    let split = Situation { is_split: true, ..now };
    assert!(both(&rows(&one, &folder, &split, Some(&file)))[1].contains(&"move_to_other_pane"));
    let shortcut = [PathBuf::from(r"C:\a\b.lnk")];
    assert!(both(&rows(&shortcut, &folder, &now, Some(&file)))[1].contains(&"go_to_target"));
    let image = [PathBuf::from(r"C:\a\b.iso")];
    assert!(both(&rows(&image, &folder, &now, Some(&file)))[1].contains(&"mount"));
    let shared = [PathBuf::from(r"\\server\b")];
    let there = Place::Folder(r"\\server".into());
    assert!(both(&rows(&shared, &there, &now, Some(&inner)))[1].contains(&"connect_drive"));
    assert_eq!(labels(&pins(0, 2)), words("open open_in_new_tab move_up move_down pin.group unpin"));
    assert_eq!(
        labels(&drive_menu(&PathBuf::from(r"C:\"), Leaves::Never, Tools::None)),
        words("open open_in_new_tab open_terminal open_terminal_as_admin properties")
    );
    assert!(labels(&drive_menu(&PathBuf::from(r"E:\"), Leaves::Ejects, Tools::All)).contains(&"eject"));
}

#[test]
fn items_of_a_list_have_no_rows_that_need_one_folder() {
    let list = Place::List(Listed::Saved(ListId(1)));
    let two = [PathBuf::from(r"C:\a\b.txt"), r"D:\c.txt".into()];
    let now = |selected| Situation { in_folder: false, in_list: true, ..folder_with(selected) };
    let first = "cut copy rename delete open preview make_archive share send_to copy_path properties";
    let more = "copy_to move_to put_on_shelf checksums compare check_for_viruses copy_path_as";
    assert_eq!(both(&rows(&two, &list, &now(2), None)), [words(first), words(more)]);
    let inner = Kind { folder: true, verbs: vec![] };
    let [first, more] = both(&rows(&two[..1], &list, &now(1), Some(&inner)));
    assert!(first.contains(&"show_in_folder") && first.contains(&"open_terminal"));
    assert!(more.contains(&"open_terminal_as_admin") && !more.contains(&"make_link"));
}

#[test]
fn an_archive_can_be_extracted_and_an_open_one_has_only_rows_that_work() {
    let folder = Place::Folder(r"C:\a".into());
    let archive = [PathBuf::from(r"C:\a\old.zip")];
    let file = Kind { folder: false, verbs: vec![] };
    let now = Situation { only_archives: true, ..folder_with(1) };
    let closed = rows(&archive, &folder, &now, Some(&file));
    let [first, more] = both(&closed);
    assert_eq!(
        first,
        words(
            "cut copy rename delete open open_in_new_tab open_with preview extract make_archive share send_to copy_path
            open_terminal properties"
        )
    );
    assert!(more.contains(&"test_archive"));
    let ways = find(&closed.first, "menus.extract").sub.as_ref().unwrap();
    assert_eq!(labels(ways), words("extract.here extract.to_folder extract.smart extract.to"));
    assert_eq!(find(ways, "menus.extract.to_folder").name.as_ref().unwrap(), "Extract to \"old\"");
    assert!(ways.all().all(|row| row.blocked.is_none()));

    let open = Place::Folder(archive[0].clone());
    let inside = [archive[0].join("one.txt")];
    let now = Situation { in_archive: true, is_read_only: true, ..folder_with(1) };
    let packed = rows(&inside, &open, &now, None);
    let first = words("cut copy rename delete open preview extract.selected extract.to copy_path");
    assert_eq!(both(&packed), [first.clone(), words("copy_to")]);
    let blocked: Vec<_> = packed.all().filter_map(|row| row.blocked).collect();
    assert_eq!(blocked, ["menus.why.in_archive", "menus.why.read_only", "menus.why.read_only"]);
    let split = Situation { is_split: true, ..now };
    assert_eq!(both(&rows(&inside, &open, &split, None)), [first, words("copy_to copy_to_other_pane")]);
    let empty = rows(&[], &open, &Situation { selected: 0, ..now }, None);
    assert_eq!(
        both(&empty),
        [
            words("new_folder new_file paste undo sort view show_hidden refresh extract"),
            words("paste_special select_matching test_archive copy_path")
        ]
    );
    assert!(find(&empty.first, "menus.extract").sub.as_ref().unwrap().all().all(|row| row.blocked.is_none()));
}

#[test]
fn what_is_on_a_server_has_no_rows_of_other_programs() {
    let folder = remote_path("Office", "docs");
    let one = [folder.join("a.txt")];
    let place = Place::Folder(folder);
    let now = Situation { on_server: true, ..folder_with(1) };
    let kind = |folder| Kind { folder, verbs: vec![] };
    assert_eq!(
        both(&rows(&one, &place, &now, Some(&kind(false)))),
        [words("cut copy rename delete open preview copy_path"), words("copy_to move_to")]
    );
    assert_eq!(
        both(&rows(&one, &place, &now, Some(&kind(true)))),
        [words("cut copy rename delete open open_in_new_tab preview pin copy_path"), words("copy_to move_to")]
    );
    let empty = rows(&[], &place, &Situation { on_server: true, ..folder_with(0) }, None);
    assert_eq!(
        both(&empty),
        [
            words("new_folder new_file paste undo sort view show_hidden refresh"),
            words("paste_special select_matching copy_path")
        ]
    );
    assert_eq!(labels(&server_menu("Office")), words("open open_in_new_tab server.change server.remove"));
}

#[test]
fn the_bin_of_one_drive_can_be_emptied_when_there_are_several() {
    let bin = Situation { in_recycle_bin: true, ..Situation::default() };
    let drive = |name: &str, root: &str| (name.to_owned().into(), PathBuf::from(root));
    let shown = |bin_drives| Shown { bin_drives, ..Shown::default() };
    let one = levels(&[], &Place::RecycleBin, &bin, &shown(vec![drive("Windows (C:)", r"C:\")]), None).first;
    assert_eq!(labels(&one), ["select_all", "refresh", "empty_recycle_bin"]);
    let both = shown(vec![drive("Windows (C:)", r"C:\"), drive("Work (D:)", r"D:\")]);
    let both = levels(&[], &Place::RecycleBin, &bin, &both, None).first;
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
    assert_eq!(both(&in_bin), [vec!["restore", "delete_forever"], vec![]]);
    assert!(in_bin.all().all(|row| row.blocked.is_none()));
    assert_eq!(
        labels(&rows(&[], &Place::RecycleBin, &bin, None).first),
        ["select_all", "refresh", "empty_recycle_bin"]
    );
    let on_home = rows(&item, &Place::Home, &Situation::default(), None);
    assert_eq!(
        both(&on_home),
        [
            words("open open_with show_in_folder share send_to copy_path properties"),
            words("older_versions check_for_viruses show_in_explorer copy_path_as")
        ]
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
    let empty = levels(&[], &Place::Folder(r"C:\a".into()), &folder_with(0), &shown, None);
    assert_eq!(checked(&empty.first), ["show_hidden"]);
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
    assert_eq!(find(&empty.first, "menus.paste").blocked, Some("menus.why.nothing_to_paste"));
    assert_eq!(find(&empty.first, "menus.undo").blocked, Some("menus.why.nothing_to_undo"));
    let can_paste = Situation { can_paste: true, ..folder_with(0) };
    assert_eq!(find(&rows(&[], &folder, &can_paste, None).first, "menus.paste").blocked, None);
    let two = rows(&[r"C:\a\b".into(), r"C:\a\c".into()], &folder, &folder_with(2), None);
    assert_eq!(find(&two.first, "menus.rename").blocked, None);
}

#[test]
fn shortcuts_come_from_the_action_table() {
    let map = backend_core::actions::KeyMap::default();
    let text = |id: ActionId| crate::ui::text::shortcut(map.of(id).next().unwrap());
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
    let app = OtherApp { name: "Notes".into(), id: "none".into(), icon: None };
    let text = gpui::black().into();
    let mut menus = vec![
        pins(0, 1),
        drive_menu(&item[0], Leaves::Disconnects, Tools::None),
        pin_group_menu(Rc::new(|_, _, _| {})),
        groups(vec!["Work".into()], Some("Work".into()), Rc::new(|_, _, _| {})),
        new_menu(),
        tab_menu(true, &Situation::default(), Rc::new(|_, _, _| {})),
        tab_menu(false, &Situation::default(), Rc::new(|_, _, _| {})),
        drop_menu(Rc::new(|_: Dropped, _, _| {}), true, true),
        apps_menu(Apps::Looking, &item[0], text),
        apps_menu(Apps::NotForFolders, &item[0], text),
        apps_menu(Apps::Found(vec![app], verbs.clone()), &item[0], text),
    ];
    for by in [SortBy::Name, SortBy::Date, SortBy::Type, SortBy::Size] {
        let order = SortOrder { by, ..SortOrder::default() };
        menus.extend([arrange_menu(&Shown { order, ..Shown::default() }), view_menu(&Shown::default())]);
    }
    for place in [Place::Home, Place::RecycleBin, Place::Folder(r"C:\".into())] {
        for folder in [true, false] {
            let kind = Kind { folder, verbs: verbs.clone() };
            for levels in [rows(&item, &place, &everything, Some(&kind)), rows(&[], &place, &everything, None)] {
                menus.extend([levels.first, Menu::new(levels.more), Menu::new(vec![levels.others.unwrap()])]);
            }
        }
    }
    let codes =
        ["not_found", "access_denied", "no_app", "clipboard_busy", "nothing_selected", "failed", "new"].map(problem);
    let keys = menus.iter().flat_map(Menu::all).flat_map(|row| [Some(row.label), row.blocked]).flatten();
    for key in
        keys.chain(codes).chain(["menus.title", MORE, TOOLS, OTHERS, WAITING, NOTHING]).filter(|key| !key.is_empty())
    {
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

#[test]
fn photos_offer_nothing_that_belongs_to_one_folder() {
    let shown = Shown { in_photos: true, ..Shown::default() };
    let labels = |menu: Menu| menu.groups.into_iter().flatten().map(|row| row.label).collect::<Vec<_>>();
    let view = labels(view_menu(&shown));
    assert!(view.contains(&"menus.view.icons") && view.contains(&"menus.view.larger"));
    assert!(!view.contains(&"menus.view.flat") && !view.contains(&"menus.rule.usual"));
    let sort = labels(arrange_menu(&shown));
    assert!(sort.contains(&"menus.sort.date") && sort.contains(&"menus.group"));
}

#[test]
fn a_list_in_a_list_opens_below_its_row_and_closes_again() {
    let row = |label| Row::new("copy", label, Choice::Nothing);
    let deeper = Row::sub("copy", "deeper", Menu::new(vec![vec![row("two")]]));
    let deep = Row::sub("copy", "inner", Menu::new(vec![vec![row("one")], vec![deeper]]));
    let beside = Menu::new(vec![vec![row("first"), deep, row("last")]]);
    let mut menu = Menu::new(vec![vec![Row::sub("copy", "outer", beside)]]);
    let mut shown = |names: &[&'static str]| {
        menu.unfold(&names.iter().map(|name| SharedString::from(*name)).collect::<Vec<_>>());
        let beside = menu.row(0).unwrap().sub.as_ref().unwrap();
        assert_eq!(beside.is_unfolded(1), names.contains(&"inner"));
        beside.all().map(|row| (row.label, row.inside)).collect::<Vec<_>>()
    };
    let closed = [("first", 0), ("inner", 0), ("last", 0)];
    assert_eq!(shown(&[]), closed);
    assert_eq!(shown(&["inner"]), [("first", 0), ("inner", 0), ("one", 1), ("deeper", 1), ("last", 0)]);
    let all = [("first", 0), ("inner", 0), ("one", 1), ("deeper", 1), ("two", 2), ("last", 0)];
    assert_eq!(shown(&["deeper", "inner"]), all);
    assert_eq!(shown(&["deeper", "inner"]), all, "doing it again changes nothing");
    assert_eq!(shown(&["deeper"]), closed);
}
