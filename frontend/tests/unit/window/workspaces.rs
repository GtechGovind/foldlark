use backend_core::navigation::Place;
use gpui::{Entity, TestAppContext, VisualTestContext, size};

use super::*;
use crate::{
    app::Command,
    window::tests::{Folder, messages, place, run, spoken, start, until, windows},
};

/// Saves what is open as a workspace, by the dialog.
fn save(view: &Entity<MainWindow>, name: &str, cx: &mut VisualTestContext) {
    run(view, Command::Action(ActionId::SaveWorkspace), cx);
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

fn tabs(view: &Entity<MainWindow>, cx: &TestAppContext) -> Vec<Place> {
    view.read_with(cx, |view, _| view.tabs.all().iter().map(|tab| tab.panes.active().current().place.clone()).collect())
}

fn is_in(view: &Entity<MainWindow>, name: &str, cx: &mut VisualTestContext) {
    until(cx, |cx| view.read_with(cx, |view, _| view.workspace.as_deref() == Some(name)));
}

/// A window with the workspaces Work (one and two, split) and Photos (three).
fn two(cx: &mut TestAppContext) -> (Folder, Entity<MainWindow>, &mut VisualTestContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    cx.simulate_resize(size(px(1440.), px(900.)));
    run(&view, Command::GoInNewTab(Place::Folder(folder.make("two"))), cx);
    cx.simulate_keystrokes("ctrl-shift-p ctrl-shift-d");
    save(&view, "Work", cx);
    is_in(&view, "Work", cx);
    cx.simulate_keystrokes("ctrl-t");
    run(&view, Command::Go(Place::Folder(folder.make("three"))), cx);
    (folder, view, cx)
}

#[gpui::test]
fn ctrl_k_switches_between_workspaces(cx: &mut TestAppContext) {
    let (folder, view, cx) = two(cx);
    let places = ["one", "two", "three"].map(|name| Place::Folder(folder.0.join(name)));
    save(&view, "Photos", cx);
    is_in(&view, "Photos", cx);
    cx.simulate_keystrokes("ctrl-w");
    assert_eq!(tabs(&view, cx).len(), 2);

    // Work is as its own name left it, with the third tab that was opened in it before the next was saved.
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input("work");
    until(cx, |cx| spoken(cx).iter().any(|node| node["label"] == "Work" && node["role"] == "ListBoxOption"));
    cx.simulate_keystrokes("enter");
    is_in(&view, "Work", cx);
    assert_eq!(tabs(&view, cx)[..2], places[..2]);
    let first = view.read_with(cx, |view, _| view.tabs.all()[0].panes.count());
    assert_eq!(first, 3);
    assert!(spoken(cx).iter().any(|node| node["label"] == "Workspace Work"));

    // The closed tab of Photos is still closed.
    run(&view, Command::OpenWorkspace("Photos".into()), cx);
    is_in(&view, "Photos", cx);
    assert_eq!(tabs(&view, cx), places[..2]);
}

#[gpui::test]
fn tabs_without_a_name_can_come_back(cx: &mut TestAppContext) {
    let (folder, view, cx) = two(cx);
    run(&view, Command::Action(ActionId::RemoveWorkspace), cx);
    until(cx, |cx| view.read_with(cx, |view, _| view.workspace.is_none()));
    // Its tabs stayed open.
    assert_eq!(tabs(&view, cx).len(), 3);
    run(&view, Command::OpenWorkspace("Work".into()), cx);
    until(cx, |cx| messages(cx) == 1);
    assert_eq!(tabs(&view, cx).len(), 3);

    save(&view, "Again", cx);
    is_in(&view, "Again", cx);
    run(&view, Command::Action(ActionId::NewWindow), cx);
    let other = windows(cx).into_iter().map(|(_, other)| other).find(|other| *other != view).unwrap();
    other.update_in(cx, |other, window, cx| other.open_workspace("Again".into(), window, cx));
    cx.run_until_parked();
    // It is open in the first window, so that one answers, and nothing is there twice.
    assert_eq!(other.read_with(cx, |other, _| (other.workspace.clone(), other.tabs.all().len())), (None, 1));
    assert!(matches!(place(&view, cx), Place::Folder(here) if here.starts_with(&folder.0)));
}

#[gpui::test]
fn a_name_is_given_only_once(cx: &mut TestAppContext) {
    let (_folder, view, cx) = two(cx);
    save(&view, "WORK", cx);
    until(cx, |cx| messages(cx) == 1);
    is_in(&view, "Work", cx);
    run(&view, Command::Action(ActionId::RenameWorkspace), cx);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("Office");
    cx.simulate_keystrokes("enter");
    is_in(&view, "Office", cx);
}

#[test]
fn every_problem_has_a_text_of_its_own() {
    for code in ["name_taken", "not_there", "damaged", "too_many", "disk_full", "access_denied", "failed"] {
        assert_ne!(crate::ui::text::t(problem(code)), problem(code));
    }
}
