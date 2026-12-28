use super::*;
use crate::navigation::{Place, Side, Tabs};

/// A window with one tab for each of `folders`, the last one in front.
fn window(name: &str, folders: &[&str]) -> SavedWindow {
    let mut tabs = Tabs::new(Place::Folder(folders[0].into()));
    for folder in &folders[1..] {
        tabs.open(Place::Folder(folder.into()), true);
    }
    let tabs: Vec<_> = tabs.all().iter().map(|tab| tab.save()).collect();
    SavedWindow { place: None, active: tabs.len() - 1, tabs, workspace: Some(name.into()) }
}

#[test]
fn a_workspace_comes_back_with_its_tabs_and_panes() {
    let mut tabs = Tabs::new(Place::Folder(r"C:\A".into()));
    let panes = &mut tabs.active_mut().unwrap().panes;
    panes.toggle_split();
    panes.toggle_split_down();
    let tab = tabs.active().unwrap().save();
    let mut all = Workspaces::default();
    all.add(SavedWindow { tabs: vec![tab], ..window(" Taxes ", &[r"C:\A"]) }).unwrap();
    let back = Workspaces::read(&all.write().unwrap()).unwrap();
    assert_eq!(back, all);
    // Capital letters do not matter, and the name is the one that was given.
    let window = back.get("taxes").unwrap();
    assert_eq!(window.workspace.as_deref(), Some("Taxes"));
    let tabs = Tabs::restore(window.tabs, window.active).unwrap();
    let sides: Vec<_> = tabs.active().unwrap().panes.sides().collect();
    assert_eq!(sides, [Side::Left, Side::LowerLeft, Side::Right]);
}

#[test]
fn names_are_never_mixed_up() {
    let mut all = Workspaces::default();
    assert_eq!(all.add(window("  ", &[r"C:\A"])), Err(WorkspaceError::Empty));
    assert_eq!(all.add(SavedWindow { tabs: Vec::new(), ..window("A", &[r"C:\A"]) }), Err(WorkspaceError::Empty));
    all.add(window("Work", &[r"C:\A"])).unwrap();
    all.add(window("Über", &[r"C:\B"])).unwrap();
    assert_eq!(all.add(window("work", &[r"C:\C"])), Err(WorkspaceError::NameTaken));
    assert_eq!(all.rename("Work", "ÜBER"), Err(WorkspaceError::NameTaken));
    assert_eq!(all.rename("Home", "House"), Err(WorkspaceError::NotThere));
    assert_eq!(all.rename("Work", " "), Err(WorkspaceError::Empty));
    all.rename("work", "WORK").unwrap();
    assert_eq!(all.names().collect::<Vec<_>>(), ["WORK", "Über"]);
}

#[test]
fn a_window_keeps_its_own_workspace_up_to_date() {
    let mut all = Workspaces::default();
    all.add(window("Work", &[r"C:\A"])).unwrap();
    all.keep(window("Work", &[r"C:\A", r"C:\B"]));
    assert_eq!(all.get("Work").unwrap(), window("Work", &[r"C:\A", r"C:\B"]));
    // Without tabs the last ones stay, and a window without a workspace changes nothing.
    let before = all.clone();
    all.keep(SavedWindow { tabs: Vec::new(), ..window("Work", &[r"C:\A"]) });
    all.keep(SavedWindow { workspace: None, ..window("Work", &[r"C:\C"]) });
    assert_eq!(all, before);
    // What was removed does not come back because a window still has it open.
    all.remove("Work").unwrap();
    all.keep(window("Work", &[r"C:\A"]));
    assert_eq!((all.names().count(), all.remove("Work")), (0, Err(WorkspaceError::NotThere)));
}

#[test]
fn what_makes_no_sense_is_left_out() {
    assert!(Workspaces::read(b"{").is_none());
    let odd = r#"{ "workspaces": [7, { "name": "no tabs" }, { "name": " ", "tabs": [] },
        { "name": "empty", "tabs": [{ "panes": [] }] },
        { "name": "good", "tabs": [3, { "panes": [{ "visits": [{ "place": "home" }] }] }], "active": 9 }] }"#;
    let all = Workspaces::read(odd.as_bytes()).unwrap();
    assert_eq!(all.names().collect::<Vec<_>>(), ["good"]);
    let window = all.get("good").unwrap();
    assert!(Tabs::restore(window.tabs, window.active).is_some());
}
