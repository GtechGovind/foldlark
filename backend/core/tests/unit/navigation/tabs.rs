use super::*;
use crate::items::SavedSelection;

fn folder(name: usize) -> Place {
    Place::Folder(format!(r"C:\{name}").into())
}

/// Tabs 0, 1, 2 and 3. The first is active.
fn four() -> (Tabs, [TabId; 4]) {
    let mut tabs = Tabs::new(folder(0));
    let first = tabs.all()[0].id();
    let ids = [first, tabs.open(folder(1), false), tabs.open(folder(2), false), tabs.open(folder(3), false)];
    (tabs, ids)
}

fn order(tabs: &Tabs, ids: &[TabId]) -> Vec<usize> {
    tabs.all().iter().map(|tab| ids.iter().position(|id| *id == tab.id()).unwrap()).collect()
}

fn active(tabs: &Tabs) -> TabId {
    tabs.active().unwrap().id()
}

#[test]
fn closing_goes_to_the_next_tab_and_the_last_one_empties_the_window() {
    let (mut tabs, ids) = four();
    assert_eq!(active(&tabs), ids[0]);
    tabs.activate(ids[2]);
    assert!(tabs.take(ids[0]).is_some());
    assert_eq!(active(&tabs), ids[2]);
    tabs.take(ids[2]);
    assert_eq!(active(&tabs), ids[3]);
    tabs.take(ids[3]);
    assert_eq!(active(&tabs), ids[1]);
    assert!(tabs.take(ids[3]).is_none() && !tabs.is_empty());
    tabs.take(ids[1]);
    assert!(tabs.is_empty() && tabs.active().is_none());
    // Keys that still arrive while the window closes do no harm.
    tabs.activate_next();
    tabs.activate_previous();
    assert_eq!(tabs.open(folder(9), true), active(&tabs));
}

#[test]
fn reordering_and_pinning_keep_the_active_tab() {
    let (mut tabs, ids) = four();
    tabs.move_to(ids[0], 2);
    assert_eq!(order(&tabs, &ids), [1, 2, 0, 3]);
    tabs.move_to(ids[3], 0);
    assert_eq!(order(&tabs, &ids), [3, 1, 2, 0]);
    tabs.set_pinned(ids[2], true);
    tabs.set_pinned(ids[0], true);
    tabs.set_pinned(ids[0], true);
    assert_eq!(order(&tabs, &ids), [2, 0, 3, 1]);
    // Nothing gets in front of pinned tabs, and pinned tabs stay together.
    tabs.move_to(ids[1], 0);
    tabs.move_to(ids[2], 99);
    assert_eq!(order(&tabs, &ids), [0, 2, 1, 3]);
    tabs.set_pinned(ids[0], false);
    assert_eq!(order(&tabs, &ids), [2, 0, 1, 3]);
    assert_eq!(active(&tabs), ids[0]);
    tabs.activate_previous();
    tabs.activate_previous();
    assert_eq!(active(&tabs), ids[3]);
    tabs.activate_next();
    assert_eq!(active(&tabs), ids[2]);
}

#[test]
fn a_duplicate_has_its_own_history() {
    let (mut tabs, ids) = four();
    tabs.active_mut().unwrap().panes.active_mut().go(folder(7));
    tabs.set_pinned(ids[0], true);
    let copy = tabs.duplicate(ids[0]).unwrap();
    assert_eq!((active(&tabs), tabs.all()[1].id()), (copy, copy));
    assert!(!tabs.get(copy).unwrap().is_pinned());
    assert!(tabs.get_mut(copy).unwrap().panes.active_mut().back());
    assert_eq!(tabs.get(ids[0]).unwrap().panes.active().current().place, folder(7));
}

#[test]
fn a_tab_moves_to_another_window_with_everything_it_has() {
    let (mut tabs, ids) = four();
    let saved = SavedSelection { names: vec!["x".into()], focused: None };
    let history = tabs.get_mut(ids[1]).unwrap().panes.active_mut();
    history.leave(33.0, saved.clone());
    history.go(folder(8));

    let mut window = Tabs::from_tab(tabs.take(ids[1]).unwrap());
    assert!(tabs.get(ids[1]).is_none());
    tabs.insert(window.take(ids[1]).unwrap(), 2);
    assert!(window.is_empty());
    assert_eq!(order(&tabs, &ids), [0, 2, 1, 3]);
    assert_eq!(active(&tabs), ids[1]);
    let history = tabs.active_mut().unwrap().panes.active_mut();
    assert!(history.back());
    assert_eq!((history.current().scroll, &history.current().selection), (33.0, &saved));
}
