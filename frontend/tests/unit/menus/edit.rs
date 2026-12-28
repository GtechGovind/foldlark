use super::{super::rows::Choice, *};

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

fn rows(text: &'static str) -> Vec<Row> {
    text.split_whitespace().map(row).collect()
}

/// Buttons, then groups.
fn menu(texts: &[&'static str]) -> Levels {
    let first = Menu { tiles: rows(texts[0]), ..Menu::new(texts[1..].iter().map(|text| rows(text)).collect()) };
    Levels { first, ..Levels::default() }
}

/// The buttons, the groups, and after a line those of "More" and "Other apps".
fn ids(levels: &Levels) -> Vec<String> {
    let ids = |rows: &Vec<Row>| rows.iter().map(Row::id).collect::<Vec<_>>().join(" ");
    let mut all: Vec<_> = [ids(&levels.first.tiles)].into_iter().chain(levels.first.groups.iter().map(ids)).collect();
    for lower in [&levels.more[..], levels.others.as_slice()] {
        let lower: Vec<_> = lower.iter().map(ids).filter(|ids| !ids.is_empty()).collect();
        if !lower.is_empty() {
            all.push(format!("- {}", lower.join(", ")));
        }
    }
    all
}

fn shown(plain: &Levels, edit: &MenuEdit) -> Vec<String> {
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

    edit.shift(parts(&all.first, &edit), "pin", false);
    assert_eq!(shown(&plain, &edit), ["copy", "print", "open pin"]);
    assert!(!can_move(&all.first, &edit, "print", true) && !can_move(&all.first, &edit, "print", false));
    assert!(can_move(&all.first, &edit, "copy", false) && !can_move(&all.first, &edit, "copy", true));
}

#[test]
fn a_new_entry_goes_below_the_one_it_is_below() {
    let edit = MenuEdit { parts: vec![vec![], vec!["print".into(), "open".into()]], ..MenuEdit::default() };
    let plain = menu(&["", "first open new view", "print"]);
    assert_eq!(shown(&plain, &edit), ["", "first print open new view"]);
}

#[test]
fn entries_go_to_the_first_level_and_back() {
    let plain = Levels { more: vec![rows("sums test"), rows("list")], ..menu(&["", "open view", "about"]) };
    let mut edit = MenuEdit::default();
    edit.raise("list", true, false);
    edit.raise("sums", true, false);
    edit.raise("open", false, true);
    assert_eq!(shown(&plain, &edit), ["", "view", "list sums", "about", "- open, test"]);
    // Up there it can be moved like the others.
    let all = edited(&plain, &edit, true, &|_| true);
    assert!(can_move(&all.first, &edit, "sums", false) && !can_move(&all.first, &edit, "test", false));
    edit.shift(parts(&all.first, &edit), "list", false);
    assert_eq!(shown(&plain, &edit), ["", "view list", "sums", "about", "- open, test"]);
    // One more after that, and one that was moved goes back.
    edit.raise("test", true, false);
    edit.raise("list", false, false);
    assert_eq!(shown(&plain, &edit), ["", "view", "sums", "test", "about", "- open, list"]);
    // At the top from below, also after it was put there.
    edit.pin("open", true);
    assert_eq!(shown(&plain, &edit)[1..3], ["open", "view"]);
}

#[test]
fn an_entry_of_another_program_finds_its_place_without_moving_others() {
    let mut plain = Levels { others: Some(Vec::new()), ..menu(&["", "open", "view"]) };
    let mut edit = MenuEdit::default();
    edit.raise("x/Pack", true, false);
    edit.pin("x/Scan", true);
    edit.show("x/Gone", false);
    let before = ["", "x/Scan", "open", "x/Pack", "view"];
    assert_eq!(shown(&plain, &edit), before);
    let waits = |plain: &Levels| edited(plain, &edit, false, &|_| true).all().filter(|row| row.name.is_some()).count();
    assert_eq!(waits(&plain), 2);

    plain.others = Some(["x/Pack", "x/More", "x/Gone"].map(theirs).into());
    assert_eq!(shown(&plain, &edit), [&before[..], &["- x/More"]].concat());
    // One that did not come the last time gets no place, and moves nothing when it comes after all.
    let late = edited(&plain, &edit, false, &|id| id != "x/Pack");
    assert_eq!(ids(&late), ["", "x/Scan", "open", "view", "- x/Pack x/More"]);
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
