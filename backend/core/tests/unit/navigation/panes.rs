use super::*;

fn folder(path: &str) -> Place {
    Place::Folder(path.into())
}

#[test]
fn splitting_shows_the_same_place_and_unsplitting_keeps_the_active_side() {
    let mut panes = Panes::new(folder(r"C:\a"));
    panes.switch_side();
    assert_eq!((panes.active_side(), panes.side(Side::Right).is_none()), (Side::Left, true));
    panes.toggle_split();
    assert!(panes.is_split());
    panes.switch_side();
    assert_eq!(panes.active().current().place, folder(r"C:\a"));
    panes.active_mut().go(folder(r"C:\b"));
    assert_eq!(panes.side(Side::Left).unwrap().current().place, folder(r"C:\a"));
    panes.toggle_split();
    assert_eq!((panes.is_split(), panes.active_side()), (false, Side::Left));
    assert_eq!(panes.active().current().place, folder(r"C:\b"));
    assert!(panes.active().can_go_back());
}

#[test]
fn copy_and_move_use_the_other_side() {
    let mut panes = Panes::new(folder(r"C:\a"));
    assert_eq!(panes.copy_target(), Err(PaneError::NotSplit));
    panes.toggle_split();
    assert_eq!(panes.copy_target().unwrap(), &ItemPath::from(r"C:\a"));
    assert_eq!(panes.move_target().unwrap_err().code(), "same_folder");
    panes.active_mut().go(folder(r"c:\A"));
    assert_eq!(panes.move_target(), Err(PaneError::SameFolder));
    panes.active_mut().go(folder(r"C:\b"));
    assert_eq!(panes.move_target().unwrap(), &ItemPath::from(r"C:\a"));
    panes.switch_side();
    assert_eq!(panes.move_target().unwrap(), &ItemPath::from(r"C:\b"));
    panes.switch_side();
    panes.active_mut().go(Place::Home);
    panes.switch_side();
    assert_eq!(panes.copy_target(), Err(PaneError::NotAFolder));
}

#[test]
fn swapped_sides_keep_their_history_and_the_active_folder() {
    let mut panes = Panes::new(folder(r"C:\a"));
    assert!(!panes.swap());
    panes.toggle_split();
    panes.switch_side();
    panes.active_mut().go(folder(r"C:\b"));
    assert!(panes.swap());
    assert_eq!((panes.active_side(), &panes.active().current().place), (Side::Left, &folder(r"C:\b")));
    assert!(panes.active().can_go_back());
    assert_eq!(panes.side(Side::Right).unwrap().current().place, folder(r"C:\a"));
}
