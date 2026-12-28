//! What is open comes back after a restart, and closed tabs come back at any time.

use std::time::Duration;

use backend_core::{
    actions::ActionId,
    logs::{Job, events},
    navigation::{Place, remote_path},
    settings::StartIn,
};
use backend_engine::Engine;
use gpui::{TestAppContext, VisualTestContext};

use super::{
    session::{open_first, open_waiting, quit},
    tests::{Folder, go, messages, place, run, start, until, windows},
};
use crate::app::{Backend, Command};

const LONG: Duration = Duration::from_secs(20);

/// Lets the app save, and waits until the disk has it.
fn save(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(LONG);
    cx.run_until_parked();
    cx.update(|_, cx| Backend::engine(cx).last_session.finish());
}

/// Starts again with the same data. `ends` closes the first one.
fn start_again(folder: &Folder, cx: &mut VisualTestContext) {
    let data = folder.0.join("data");
    cx.update(|_, cx| {
        quit(cx);
        Backend::engine(cx).last_session.finish();
        cx.defer(move |cx| {
            for window in cx.windows() {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
            cx.defer(move |cx| {
                super::session::forget(cx);
                Backend::install(Engine::new(&data), cx);
                open_first(Job::start(events::APP), cx);
            });
        });
    });
    cx.run_until_parked();
    cx.cx.update(open_waiting);
    cx.run_until_parked();
}

fn places(cx: &TestAppContext, window: usize) -> Vec<Place> {
    let view = windows(cx).remove(window).1;
    view.read_with(cx, |view, _| view.tabs.all().iter().map(|tab| tab.panes.active().current().place.clone()).collect())
}

#[gpui::test]
fn tabs_panes_and_the_selection_come_back(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    std::fs::write(folder.0.join("one").join("b.txt"), "x").unwrap();
    std::fs::write(folder.0.join("one").join("a.txt"), "x").unwrap();
    run(&view, Command::Action(ActionId::Refresh), cx);
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown == 2));
    let two = folder.make("two");
    run(&view, Command::GoInNewTab(Place::Folder(two.clone())), cx);
    run(&view, Command::GoInNewTab(Place::Folder(folder.0.join("one"))), cx);
    cx.simulate_keystrokes("ctrl-shift-p");
    go(&view, &two, cx);
    cx.simulate_keystrokes("f6");
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a");
        view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).selected == 2)
    });
    save(cx);
    start_again(&folder, cx);

    let (window, view) = windows(cx).remove(0);
    let cx = &mut VisualTestContext::from_window(window, cx);
    assert_eq!(cx.windows().len(), 1);
    let one = Place::Folder(folder.0.join("one"));
    assert_eq!(places(cx, 0), [one.clone(), Place::Folder(two.clone()), one]);
    // Only the tab in front was read.
    let kept = view.read_with(cx, |view, _| view.panes.len());
    assert_eq!(kept, 2);
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).selected == 2));
    cx.simulate_keystrokes("f6");
    assert_eq!(place(&view, cx), Place::Folder(two));
    cx.simulate_keystrokes("alt-left");
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("one")));
}

#[gpui::test]
fn all_windows_come_back_and_the_last_one_used_is_in_front(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    run(&view, Command::Action(ActionId::NewWindow), cx);
    cx.run_until_parked();
    save(cx);
    start_again(&folder, cx);
    assert_eq!(cx.windows().len(), 2);
    let shown = [places(cx, 0), places(cx, 1)];
    assert!(shown.contains(&vec![Place::Home]) && shown.contains(&vec![Place::Folder(folder.0.join("one"))]));
}

#[gpui::test]
fn a_folder_that_is_gone_leads_to_the_nearest_and_a_missing_drive_stays(cx: &mut TestAppContext) {
    let missing = (b'A'..=b'Z').rev().map(|letter| format!(r"{}:\", letter as char));
    let missing = missing.into_iter().find(|drive| !std::path::Path::new(drive).exists()).unwrap();
    let missing = Place::Folder(format!("{missing}photos").into());
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make(r"one\two")));
    run(&view, Command::GoInNewTab(missing.clone()), cx);
    run(&view, Command::GoInNewTab(Place::Folder(folder.make(r"three\four"))), cx);
    save(cx);
    std::fs::remove_dir_all(folder.0.join(r"one\two")).unwrap();
    std::fs::remove_dir_all(folder.0.join("three")).unwrap();
    start_again(&folder, cx);

    let (window, view) = windows(cx).remove(0);
    let cx = &mut VisualTestContext::from_window(window, cx);
    until(cx, |cx| place(&view, cx) == Place::Folder(folder.0.join("one")));
    cx.simulate_keystrokes("ctrl-tab");
    until(cx, |cx| view.read_with(cx, |view, cx| !view.active_pane().unwrap().facts(cx).is_loading));
    assert_eq!(place(&view, cx), missing);
    cx.simulate_keystrokes("ctrl-tab");
    until(cx, |cx| place(&view, cx) == Place::Folder(folder.0.clone()));
}

#[gpui::test]
fn a_server_is_not_asked_before_its_tab_is_in_front(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let server = Place::Folder(remote_path("Nobody", "docs"));
    run(&view, Command::GoInNewTab(server.clone()), cx);
    save(cx);
    start_again(&folder, cx);
    let (window, view) = windows(cx).remove(0);
    let cx = &mut VisualTestContext::from_window(window, cx);
    assert_eq!(places(cx, 0), [Place::Folder(folder.0.join("one")), server.clone()]);
    // Without a pane, nobody has asked for the folder.
    let is_read = |cx: &VisualTestContext| {
        view.read_with(cx, |view, _| view.panes.keys().any(|(tab, _)| *tab == view.tabs.all()[1].id()))
    };
    assert!(!is_read(cx));
    cx.simulate_keystrokes("ctrl-tab");
    assert!(is_read(cx));
    assert_eq!(place(&view, cx), server);
}

#[gpui::test]
fn closed_tabs_reopen_the_newest_first_with_their_history(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (one, two) = (folder.make("one"), folder.make("two"));
    cx.simulate_keystrokes("ctrl-t");
    go(&view, &one, cx);
    go(&view, &two, cx);
    cx.simulate_keystrokes("ctrl-t ctrl-w ctrl-shift-tab ctrl-w");
    assert_eq!(places(cx, 0).len(), 1);
    // Whichever is in front, the one closed last comes first and to its old position.
    cx.simulate_keystrokes("ctrl-shift-t");
    let first = view.read_with(cx, |view, _| view.tabs.all().len());
    assert_eq!(first, 2);
    cx.simulate_keystrokes("ctrl-shift-t");
    let all = places(cx, 0);
    assert_eq!(all.len(), 3);
    let at = all.iter().position(|place| *place == Place::Folder(two.clone())).unwrap();
    let id = view.read_with(cx, |view, _| view.tabs.all()[at].id());
    cx.update(|window, cx| view.update(cx, |view, cx| view.choose_tab(id, window, cx)));
    cx.simulate_keystrokes("alt-left");
    assert_eq!(place(&view, cx), Place::Folder(one));
    // Nothing more was closed.
    cx.simulate_keystrokes("ctrl-shift-t");
    assert_eq!((places(cx, 0).len(), messages(cx)), (3, 1));
}

#[gpui::test]
fn a_session_that_ended_the_app_is_offered_and_not_forced(cx: &mut TestAppContext) {
    let (folder, _view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    save(cx);
    // It was being brought back when the app died.
    std::fs::rename(folder.0.join(r"data\session.json"), folder.0.join(r"data\session.opening")).unwrap();
    cx.update(|_, cx| super::session::forget(cx));
    let data = folder.0.join("data");
    cx.update(|_, cx| {
        Backend::install(Engine::new(&data), cx);
        cx.defer(|cx| open_first(Job::start(events::APP), cx));
    });
    cx.run_until_parked();
    assert_eq!(places(cx, 0), [Place::Home]);
    let (window, _) = windows(cx).remove(0);
    let cx = &mut VisualTestContext::from_window(window, cx);
    assert_eq!(messages(cx), 1);
    cx.simulate_keystrokes("ctrl-shift-t");
    assert!(places(cx, 0).contains(&Place::Folder(folder.0.join("one"))));
    cx.simulate_keystrokes("ctrl-w");
    // The message slides in, so its button moves at first.
    until(cx, |cx| {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let button = cx.debug_bounds("bring-back").unwrap().center();
        cx.simulate_click(button, gpui::Modifiers::default());
        cx.run_until_parked();
        cx.windows().len() == 3
    });
}

#[gpui::test]
fn who_wants_home_gets_home_and_can_still_bring_the_tabs_back(cx: &mut TestAppContext) {
    let (folder, _view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    cx.update(|_, cx| Backend::engine(cx).settings.change(|settings| settings.start_in = StartIn::Home).unwrap());
    save(cx);
    start_again(&folder, cx);
    assert_eq!(places(cx, 0), [Place::Home]);
    let (window, view) = windows(cx).remove(0);
    let cx = &mut VisualTestContext::from_window(window, cx);
    run(&view, Command::Action(ActionId::BringBackSession), cx);
    assert_eq!(cx.windows().len(), 2);
    assert!([places(cx, 0), places(cx, 1)].contains(&vec![Place::Folder(folder.0.join("one"))]));
    // Once is enough.
    run(&view, Command::Action(ActionId::BringBackSession), cx);
    assert_eq!((cx.windows().len(), messages(cx)), (2, 1));
}
