//! An archive that is shown like a folder.

use backend_core::actions::ActionId;
use backend_engine::{archives::InArchive, files::FolderEvent, operations::Fetched};
use gpui::{Modifiers, MouseButton, TestAppContext, point, px};

use super::{
    input::{drag, inner_drag::InnerDrag},
    tests::{Test, named},
    *,
};
use crate::app::FileWork;

const ARCHIVE: &str = r"C:\made up\old.zip";

/// An open archive with a folder and a file.
fn open(can_change: bool, cx: &mut TestAppContext) -> Test<'_> {
    let mut test = Test::with(Rows::default(), cx);
    test.view.update(test.cx, |view, _| view.place = Place::Folder(ARCHIVE.into()));
    let archive = InArchive { archive: ARCHIVE.into(), beside: r"C:\made up".into(), can_change };
    test.send(FolderEvent::Rows(Rows { archive: Some(archive), ..named(&["sub", "a.txt"]) }));
    test
}

fn works(test: &Test) -> Vec<FileWork> {
    let asked = test.asked.borrow().clone();
    let works = asked.into_iter().filter_map(|command| match command {
        Command::Work(work) => Some(work),
        _ => None,
    });
    works.collect()
}

fn is_dragged(test: &mut Test) -> bool {
    test.cx.update(|_, cx| cx.has_global::<InnerDrag>())
}

#[gpui::test]
fn a_drag_in_the_window_copies_without_unpacking_first(cx: &mut TestAppContext) {
    let mut test = open(true, cx);
    let (from, to) = (test.at_row(1), test.at_row(0));
    test.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    test.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    test.cx.run_until_parked();
    let [FileWork::Copy { items, to }] = &works(&test)[..] else { panic!("{:?}", works(&test)) };
    assert_eq!((&items[0], to), (&ItemPath::from(ARCHIVE).join("a.txt"), &ItemPath::from(ARCHIVE).join("sub")));
    assert!(!is_dragged(&mut test));
}

#[gpui::test]
fn leaving_the_window_takes_the_files_out_once_and_windows_goes_on(cx: &mut TestAppContext) {
    let mut test = open(false, cx);
    let (from, outside) = (test.at_row(1), point(px(900.), px(300.)));
    test.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for _ in 0..3 {
        test.cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    }
    test.cx.run_until_parked();
    let item = ItemPath::from(ARCHIVE).join("a.txt");
    assert!(
        matches!(&works(&test)[..], [FileWork::Fetch { items, reason: Fetched::Drag }] if *items == [item.clone()])
    );
    let copy = vec![ItemPath::from(r"C:\data\a.txt")];
    let other = vec![ItemPath::from(r"C:\made up\other.zip\b.txt")];
    assert!(!test.cx.update(|window, cx| drag::packed_files_ready(&other, copy.clone(), window, cx)));
    assert!(test.cx.update(|window, cx| drag::packed_files_ready(
        std::slice::from_ref(&item),
        copy.clone(),
        window,
        cx
    )));
    test.cx.run_until_parked();
    assert!(!is_dragged(&mut test));
    assert!(!test.cx.update(|_, cx| drag::is_own_drag(cx)));
    // Let go by now, so there is nothing to go on with.
    assert!(!test.cx.update(|window, cx| drag::packed_files_ready(&[item], copy, window, cx)));
}

#[gpui::test]
fn an_archive_that_cannot_change_takes_no_files_and_no_new_names(cx: &mut TestAppContext) {
    let mut test = open(false, cx);
    let at = test.at_row(1);
    let how = test.view.update_in(test.cx, |view, window, cx| {
        view.hold_over(&[r"C:\new.txt".into()], at, true, window, cx);
        view.pointer.over.as_ref().unwrap().how
    });
    assert_eq!(how, Err("files.drop.read_only"));
    test.act(ActionId::Rename);
    test.click(1, Modifiers::default());
    test.act(ActionId::Rename);
    assert!(test.view.read_with(test.cx, |view, _| view.renaming.is_none()));
}

#[gpui::test]
fn files_can_be_dropped_on_an_archive_in_the_list(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["old.zip", "a.txt"]), cx);
    let row = test.shown().iter().position(|name| name == "old.zip").unwrap();
    let at = test.at_row(row);
    let to = test.view.update_in(test.cx, |view, window, cx| {
        view.hold_over(&[r"C:\new.txt".into()], at, true, window, cx);
        view.target(view.pointer.over.as_ref().unwrap().folder)
    });
    assert_eq!(to, Some(ARCHIVE.into()));
}

#[gpui::test]
fn the_window_learns_when_only_archives_are_selected(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.zip", "b.7z", "c.txt"]), cx);
    let only = |test: &mut Test| test.view.read_with(test.cx, |view, _| view.facts().only_archives);
    assert!(!only(&mut test));
    test.click(0, Modifiers::default());
    test.click(1, Modifiers::control());
    assert!(only(&mut test));
    test.act(ActionId::SelectAll);
    assert!(!only(&mut test));
}

#[gpui::test]
fn an_archive_that_does_not_open_offers_another_app(cx: &mut TestAppContext) {
    let mut test = Test::with(Rows::default(), cx);
    test.view.update(test.cx, |view, _| view.place = Place::Folder(ARCHIVE.into()));
    test.send(FolderEvent::Failed { code: "archive_damaged", above: None });
    let archive = test.view.read_with(test.cx, |view, _| view.failed_archive());
    assert_eq!(archive, Some(ARCHIVE.into()));
}
