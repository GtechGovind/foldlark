use super::*;

fn folder(path: &str) -> Place {
    Place::Folder(path.into())
}

#[test]
fn going_back_restores_scroll_and_selection() {
    let mut history = History::new(folder(r"C:\a"));
    assert!(!history.back() && !history.forward());
    let saved = SavedSelection { names: vec!["x".into(), "y".into()], focused: Some("y".into()) };
    history.leave(120.5, saved.clone());
    history.go(folder(r"C:\a\b"));
    assert_eq!((history.current().scroll, history.current().selection.names.len()), (0.0, 0));
    history.leave(7.0, SavedSelection::default());
    assert!(history.back());
    assert_eq!(history.current(), &Visit { place: folder(r"C:\a"), scroll: 120.5, selection: saved });
    assert!(history.forward());
    assert_eq!((&history.current().place, history.current().scroll), (&folder(r"C:\a\b"), 7.0));
}

#[test]
fn a_new_place_forgets_what_was_ahead() {
    let mut history = History::new(folder(r"C:\a"));
    history.go(folder(r"C:\b"));
    history.back();
    history.go(folder(r"C:\a"));
    assert!(history.can_go_forward(), "the same place again is not a step");
    history.go(folder(r"C:\c"));
    assert!(!history.can_go_forward());
    history.back();
    assert_eq!(history.current().place, folder(r"C:\a"));
}

#[test]
fn up_selects_the_folder_we_came_from_and_ends_at_home() {
    let mut history = History::new(folder(r"C:\a\b"));
    assert!(history.up());
    assert_eq!(history.current().place, folder(r"C:\a"));
    assert_eq!(history.current().selection, SavedSelection { names: vec!["b".into()], focused: Some("b".into()) });
    assert!(history.up() && history.up());
    assert_eq!(history.current().place, Place::Home);
    assert!(!history.can_go_up() && !history.up());
    assert!(history.back());
    assert_eq!(history.current().place, folder(r"C:\"));

    // The page of a tool leads to the folder it is about.
    let mut tool = History::new(Place::Tool(Tool::Duplicates(r"C:\a".into())));
    assert!(tool.up());
    assert_eq!(tool.current().place, folder(r"C:\a"));

    let mut share = History::new(folder(r"\\server\share\a"));
    assert!(share.up() && share.up());
    assert_eq!(share.current().place, folder(r"\\server"));
    assert!(share.up());
    assert_eq!(share.current().place, Place::Tool(Tool::Network));
    assert!(share.up());
    assert_eq!(share.current().place, Place::Home);
}

#[test]
fn a_deleted_folder_is_replaced_without_an_empty_step() {
    let mut history = History::new(folder(r"C:\a"));
    history.leave(50.0, SavedSelection::default());
    for path in [r"C:\a\gone", r"C:\a", r"C:\z"] {
        history.go(folder(path));
    }
    history.back();
    history.back();
    history.replace(folder(r"C:\a"));
    assert_eq!((&history.current().place, history.current().scroll), (&folder(r"C:\a"), 50.0));
    assert!(!history.can_go_back());
    assert!(history.forward());
    assert_eq!(history.current().place, folder(r"C:\z"));
}

#[test]
fn several_steps_at_once_lead_to_the_place_in_the_list() {
    let mut history = History::new(folder(r"C:\a"));
    for path in [r"C:\b", r"C:\c", r"C:\d"] {
        history.go(folder(path));
    }
    assert_eq!(history.places(false, 2), [&folder(r"C:\c"), &folder(r"C:\b")]);
    assert!(history.jump(false, 2) && !history.jump(false, 2) && !history.jump(false, 0));
    assert_eq!(history.current().place, folder(r"C:\b"));
    assert_eq!(history.places(true, 9), [&folder(r"C:\c"), &folder(r"C:\d")]);
    assert!(!history.jump(true, usize::MAX) && history.jump(true, 2));
    assert_eq!(history.current().place, folder(r"C:\d"));
}
