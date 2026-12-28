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
    assert!(panes.swap().is_empty());
    panes.toggle_split();
    panes.switch_side();
    panes.active_mut().go(folder(r"C:\b"));
    assert_eq!(panes.swap(), [(Side::Left, Side::Right), (Side::Right, Side::Left)]);
    assert_eq!((panes.active_side(), &panes.active().current().place), (Side::Left, &folder(r"C:\b")));
    assert!(panes.active().can_go_back());
    assert_eq!(panes.side(Side::Right).unwrap().current().place, folder(r"C:\a"));
}

fn names(panes: &Panes) -> Vec<(Side, String)> {
    let name = |side| match &panes.side(side).unwrap().current().place {
        Place::Folder(folder) => folder.file_name().unwrap().to_string_lossy().into_owned(),
        other => panic!("{other:?}"),
    };
    panes.sides().map(|side| (side, name(side))).collect()
}

/// Four panes: a above b at the left, and c above d at the right. The last one is active.
fn four() -> Panes {
    let mut panes = Panes::new(folder(r"C:\a"));
    panes.toggle_split_down();
    panes.activate(Side::LowerLeft);
    panes.active_mut().go(folder(r"C:\b"));
    panes.toggle_split();
    panes.activate(Side::Right);
    panes.active_mut().go(folder(r"C:\c"));
    panes.toggle_split_down();
    panes.activate(Side::LowerRight);
    panes.active_mut().go(folder(r"C:\d"));
    panes
}

#[test]
fn four_panes_split_both_ways() {
    use Side::*;
    let mut panes = four();
    let named = |all: &[(Side, &str)]| all.iter().map(|(side, name)| (*side, name.to_string())).collect::<Vec<_>>();
    assert_eq!(names(&panes), named(&[(Left, "a"), (LowerLeft, "b"), (Right, "c"), (LowerRight, "d")]));
    // Files go to the pane that was active before.
    assert_eq!(panes.copy_target().unwrap(), &ItemPath::from(r"C:\c"));
    panes.switch_side();
    assert_eq!((panes.active_side(), panes.other_side()), (Left, LowerRight));

    // What is left moves up and to the left, and the active folder stays active.
    let moves = panes.close(Left);
    assert_eq!(moves, [(LowerLeft, Left), (Right, Right), (LowerRight, LowerRight)]);
    assert_eq!(names(&panes), named(&[(Left, "b"), (Right, "c"), (LowerRight, "d")]));
    assert_eq!(panes.active_side(), LowerRight);
    let moves = panes.close(Left);
    assert_eq!(moves, [(Right, Left), (LowerRight, LowerLeft)]);
    assert_eq!((names(&panes), panes.active_side()), (named(&[(Left, "c"), (LowerLeft, "d")]), LowerLeft));
    assert_eq!(panes.toggle_split_down(), [(LowerLeft, Left)]);
    assert_eq!((names(&panes), panes.close(Left).len()), (named(&[(Left, "d")]), 1));
}

#[test]
fn closing_a_side_keeps_both_panes_of_the_other() {
    let mut panes = four();
    panes.toggle_split();
    assert_eq!(panes.sides().collect::<Vec<_>>(), [Side::Left, Side::LowerLeft]);
    assert_eq!(panes.active().current().place, folder(r"C:\d"));
}

#[test]
fn four_panes_come_back_and_so_does_what_an_older_version_saved() {
    let panes = four();
    let mut saved = panes.save();
    let back = Panes::restore(saved.clone(), 3).unwrap();
    assert_eq!((names(&back), back.active_side()), (names(&panes), Side::LowerRight));
    // Without the pane above it, one moves up.
    let back = Panes::restore(vec![saved[1].clone(), saved[3].clone()], 1).unwrap();
    assert_eq!((back.sides().collect::<Vec<_>>(), back.active_side()), (vec![Side::Left, Side::Right], Side::Right));
    // Places that make no sense are given out anew, and nothing is lost.
    saved.iter_mut().for_each(|pane| pane.side = Side::Left);
    let back = Panes::restore(saved, 1).unwrap();
    assert_eq!((back.count(), back.active_side()), (4, Side::Right));
}
