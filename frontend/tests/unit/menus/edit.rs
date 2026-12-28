use super::*;

fn row(id: &'static str) -> Row {
    Row::new("copy", id, Choice::Nothing)
}

fn theirs(id: &str) -> Row {
    Row {
        id: Some(id.to_owned().into()),
        name: Some(id.to_owned().into()),
        ..Row::new("", "menus.other", Choice::Nothing)
    }
}

/// Buttons, then groups.
fn menu(texts: &[&'static str]) -> Menu {
    let rows = |text: &&'static str| text.split_whitespace().map(row).collect::<Vec<_>>();
    Menu { tiles: rows(&texts[0]), ..Menu::new(texts[1..].iter().map(rows).collect()) }
}

fn ids(menu: &Menu) -> Vec<String> {
    let ids = |rows: &Vec<Row>| rows.iter().map(Row::id).collect::<Vec<_>>().join(" ");
    [ids(&menu.tiles)].into_iter().chain(menu.groups.iter().map(ids)).collect()
}

fn shown(plain: &Menu, edit: &MenuEdit) -> Vec<String> {
    ids(&edited(plain, edit, false, &|_| true))
}

#[test]
fn entries_can_be_hidden_renamed_pinned_and_moved() {
    let plain = menu(&["cut copy", "open view", "print pin"]);
    let mut edit = MenuEdit::default();
    assert_eq!(shown(&plain, &edit), ["cut copy", "open view", "print pin"]);
    edit.show("view", false);
    edit.show("cut", false);
    edit.rename("open", "Go");
    edit.pin("print", true);
    assert_eq!(shown(&plain, &edit), ["copy", "print", "open", "pin"]);
    let all = edited(&plain, &edit, true, &|_| true);
    assert_eq!(ids(&all), ["cut copy", "print", "open view", "pin"]);
    assert!(all.all().any(|row| row.name.as_deref() == Some("Go")));

    edit.shift(parts(&all, &edit), "pin", false);
    assert_eq!(shown(&plain, &edit), ["copy", "print", "open pin"]);
    assert!(!can_move(&all, &edit, "print", true) && !can_move(&all, &edit, "print", false));
    assert!(can_move(&all, &edit, "copy", false) && !can_move(&all, &edit, "copy", true));
}

#[test]
fn a_new_entry_goes_below_the_one_it_is_below() {
    let edit = MenuEdit { parts: vec![vec![], vec!["print".into(), "open".into()]], ..MenuEdit::default() };
    let plain = menu(&["", "first open new view", "print"]);
    assert_eq!(shown(&plain, &edit), ["", "first print open new view"]);
}

#[test]
fn an_entry_of_another_program_finds_its_place_without_moving_others() {
    let plain = menu(&["", "open view"]);
    let mut edit =
        MenuEdit { parts: vec![vec![], vec!["open".into(), "x/Pack".into(), "view".into()]], ..MenuEdit::default() };
    edit.pin("x/Scan", true);
    edit.show("x/Gone", false);
    let mut open = edited(&plain, &edit, false, &|_| true);
    assert_eq!(ids(&open), ["", "x/Scan", "open x/Pack view"]);
    assert_eq!(open.all().filter(|row| is_waiting(row)).count(), 2);

    let rest = arrive(&mut open, ["x/Pack", "x/More", "x/Gone"].map(theirs).into(), &edit);
    assert_eq!(rest.iter().map(Row::id).collect::<Vec<_>>(), ["x/More"]);
    assert_eq!(ids(&open), ["", "x/Scan", "open x/Pack view"]);
    // Nobody waits for one that did not come the last time.
    assert_eq!(ids(&edited(&plain, &edit, false, &|id| id != "x/Scan")), ["", "open x/Pack view"]);
}

#[test]
fn each_type_of_file_has_a_menu_of_its_own() {
    let folder = Place::Folder("C:/a".into());
    let kind = |items: &[&str], place: &Place, is_folder| {
        let kind = Kind { folder: is_folder, verbs: Vec::new() };
        let items: Vec<ItemPath> = items.iter().map(Into::into).collect();
        kind_of(&items, place, Some(&kind))
    };
    assert_eq!(kind(&["C:/a/b.TXT"], &folder, false), ".txt");
    assert_eq!(kind(&["C:/a/b.txt", "C:/a/c.TXT"], &folder, false), ".txt");
    assert_eq!(kind(&["C:/a/b.txt", "C:/a/c.png"], &folder, false), "several");
    assert_eq!(kind(&["C:/a/b.d"], &folder, true), "folder");
    assert_eq!(kind(&["C:/a/b"], &folder, false), "file");
    assert_eq!(kind(&[], &folder, false), "background");
    assert_eq!(kind(&[], &Place::RecycleBin, false), "bin");
    assert_eq!(kind(&["C:/a/b"], &Place::RecycleBin, false), "deleted");
}
