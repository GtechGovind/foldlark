use std::path::PathBuf;

use super::super::tests::folder_with;
use super::*;

fn command(name: &str, arguments: &str) -> OwnCommand {
    OwnCommand { name: name.into(), program: "tool".into(), arguments: arguments.into() }
}

fn labels(items: &[&str], selected: usize, own: &[OwnCommand]) -> (Levels, Vec<&'static str>) {
    let now = folder_with(selected);
    let start = ["menus.checksums", "menus.open_terminal"];
    let checks = if items.is_empty() { Vec::new() } else { vec![Row::note(start[0])] };
    let mut menu = Levels { first: Menu::new(vec![vec![Row::note(start[1])]]), more: vec![checks], others: None };
    let items: Vec<ItemPath> = items.iter().map(PathBuf::from).collect();
    add_rows(&mut menu, &items, &now, own, items.iter().all(|item| item.extension().is_some()));
    let labels = menu.all().map(|row| row.label).filter(|label| !start.contains(label)).collect();
    (menu, labels)
}

#[test]
fn only_what_fits_the_items_is_there() {
    assert_eq!(labels(&["folder"], 1, &[]).1, ["menus.own"]);
    assert_eq!(labels(&["a.jpg"], 1, &[]).1, ["menus.change_pictures", "menus.split", "menus.own"]);
    assert_eq!(labels(&["a.jpg.001"], 1, &[]).1, ["menus.join", "menus.own"]);
    assert_eq!(labels(&["a.txt", "b.PNG"], 2, &[]).1, ["menus.change_pictures", "menus.own", "menus.list"]);
    assert_eq!(labels(&[], 0, &[]).1, ["menus.own", "menus.list"]);
}

#[test]
fn commands_have_their_names_and_wait_for_a_selection_when_they_need_one() {
    let own = [command("Pack", "{items}"), command("Here", "{folder}")];
    let rows = |selected| {
        let (menu, _) = labels(&[], selected, &own);
        let sub = menu.all().find_map(|row| row.sub.clone()).unwrap();
        sub.all().map(|row| (row.name.clone(), row.blocked.is_some())).collect::<Vec<_>>()
    };
    let named = |name: &str| Some(SharedString::from(name.to_owned()));
    assert_eq!(rows(0), [(named("Pack"), true), (named("Here"), false), (None, false)]);
    assert_eq!(rows(1)[0], (named("Pack"), false));
}
