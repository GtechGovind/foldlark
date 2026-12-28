use gpui::{Entity, TestAppContext, VisualTestContext, size};

use super::*;
use crate::{
    app::Command,
    window::tests::{go, place, run, spoken, start, until},
};
use backend_core::actions::ActionId;

fn unfold(view: &Entity<MainWindow>, is_folded: bool, cx: &mut VisualTestContext) {
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.change_sections(
                |sections| sections.change(Section::Folders, |shown| shown.is_folded = is_folded),
                window,
                cx,
            );
        });
    });
    cx.run_until_parked();
}

fn has(view: &Entity<MainWindow>, path: &Path, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| view.sidebar.tree.branches().iter().any(|branch| branch.path == path))
}

#[gpui::test]
fn the_tree_follows_the_open_folder(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make(r"one\two")));
    folder.make("other");
    let (one, two) = (folder.0.join("one"), folder.0.join(r"one\two"));
    // Folded it reads nothing.
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.sidebar.tree.branches().is_empty()));
    unfold(&view, false, cx);
    until(cx, |cx| has(&view, &two, cx));
    assert!(has(&view, &folder.0.join("other"), cx));
    // What the user closes stays closed until the next folder.
    cx.update(|_, cx| view.update(cx, |view, cx| view.close_branch(&one, cx)));
    run(&view, Command::Action(ActionId::Refresh), cx);
    cx.run_until_parked();
    assert!(!has(&view, &two, cx));
    go(&view, &folder.make(r"one\new"), cx);
    until(cx, |cx| has(&view, &folder.0.join(r"one\new"), cx));
    // The line of the open folder is on screen, and a screen reader hears its level.
    until(cx, |cx| spoken(cx).iter().any(|node| node["label"] == "new" && node["level"].as_u64() > Some(1)));
    unfold(&view, true, cx);
    assert!(view.read_with(cx, |view, _| view.sidebar.tree.branches().is_empty()));
}

#[gpui::test]
fn a_drive_that_comes_late_is_still_opened(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let one = folder.0.join("one");
    until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.drives.iter().any(|drive| one.starts_with(&drive.root))));
    unfold(&view, false, cx);
    until(cx, |cx| has(&view, &one, cx));
    // First only another drive is there, then all of them.
    let mut all = view.read_with(cx, |view, _| view.sidebar.drives.clone());
    let own = all.iter().position(|drive| one.starts_with(&drive.root)).unwrap();
    let there = std::mem::replace(&mut all[own].root, r"?:\".into());
    let show = |drives: &_, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.sidebar.drives = Clone::clone(drives);
                view.follow_tree(cx);
            });
        });
        cx.run_until_parked();
    };
    show(&all, cx);
    assert!(!has(&view, &one, cx));
    all[own].root = there;
    show(&all, cx);
    until(cx, |cx| has(&view, &one, cx));
}

#[gpui::test]
fn the_arrows_move_open_and_close(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let inside = folder.make(r"one\inside");
    unfold(&view, false, cx);
    until(cx, |cx| has(&view, &folder.0.join("one"), cx));
    until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.tree.target.is_none()));
    cx.update(|window, cx| view.update(cx, |view, cx| view.sidebar.tree.focus.clone().focus(window, cx)));
    cx.simulate_keystrokes("right");
    until(cx, |cx| has(&view, &inside, cx));
    cx.simulate_keystrokes("right enter");
    until(cx, |cx| place(&view, cx) == Place::Folder(inside.clone()));
    cx.update(|window, cx| view.update(cx, |view, cx| view.sidebar.tree.focus.clone().focus(window, cx)));
    // To the folder above, and closed.
    cx.simulate_keystrokes("left left");
    until(cx, |cx| !has(&view, &inside, cx));
}

#[gpui::test]
fn only_visible_lines_are_drawn(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    unfold(&view, false, cx);
    until(cx, |cx| view.read_with(cx, |view, _| !view.sidebar.tree.branches().is_empty()));
    let root = view.read_with(cx, |view, _| view.sidebar.tree.branches()[0].path.clone());
    let many: Vec<ItemPath> = (0..50_000).map(|number| root.join(format!("{number}"))).collect();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.sidebar.tree.tree.open(&root);
            view.sidebar.tree.tree.fill(&root, &many);
            cx.notify();
        });
    });
    cx.run_until_parked();
    let drawn = (0..200).filter(|at| cx.debug_bounds(Box::leak(format!("branch-{at}").into_boxed_str())).is_some());
    assert!((1..=MOST_LINES + 2).contains(&drawn.count()));
}
