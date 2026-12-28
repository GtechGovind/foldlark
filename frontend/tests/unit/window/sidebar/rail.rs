use gpui::{Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, size};
use serde_json::Value;

use super::*;
use crate::{
    app::{Backend, Command},
    window::tests::{go, place, run, spoken, start, until},
};

fn spot(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Option<Spot> {
    view.read_with(cx, |view, _| view.spot())
}

fn is_open(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |view, _| view.sidebar.popup.is_some())
}

fn open(view: &Entity<MainWindow>, list: List, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_list(list, window, cx)));
    cx.run_until_parked();
}

fn named(label: &str, cx: &mut VisualTestContext) -> Option<Value> {
    spoken(cx).into_iter().find(|node| node["label"] == label)
}

#[gpui::test]
fn a_small_window_has_icons_and_lists_beside_them(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_resize(size(px(760.), px(640.)));
    run(&view, Command::Action(ActionId::NewTab), cx);
    assert!(cx.debug_bounds("tab-0").is_some(), "the tab before is in sight too");
    run(&view, Command::Action(ActionId::CloseTab), cx);
    let (one, two) = (folder.make("one"), folder.make("two"));
    for (at, pin) in [&one, &two].into_iter().enumerate() {
        run(&view, Command::Pin(pin.clone()), cx);
        until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.pins.len() == at + 1));
    }
    assert_eq!(spot(&view, cx), Some(Spot::Home));
    for label in ["Home", "Recycle Bin", "Pinned", "Drives", "Elsewhere"] {
        assert!(named(label, cx).is_some(), "{label}");
    }

    open(&view, List::Pinned, cx);
    // The first row, the second, and round to the first again.
    cx.simulate_keystrokes("down down down up");
    assert!(is_open(&view, cx));
    cx.simulate_keystrokes("escape");
    assert!(!is_open(&view, cx));

    open(&view, List::Pinned, cx);
    cx.simulate_keystrokes("down tab enter");
    // A button is pressed when the key comes up again.
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
    cx.run_until_parked();
    let pins = view.read_with(cx, |view, _| view.sidebar.pins.clone());
    assert_eq!(place(&view, cx), Place::Folder(pins[1].path.clone()));
    assert!(!is_open(&view, cx));
    assert_eq!(spot(&view, cx), Some(Spot::Pinned));

    go(&view, &folder.make("three"), cx);
    assert_eq!(spot(&view, cx), Some(Spot::Drives));
    // A click beside the list only closes it.
    go(&view, &backend_core::navigation::remote_path("Nobody", ""), cx);
    assert_eq!(spot(&view, cx), Some(Spot::Elsewhere));
    open(&view, List::Elsewhere, cx);
    assert!(named("Connect to a server", cx).is_some());
    cx.simulate_keystrokes("escape");
    go(&view, &folder.make("three"), cx);
    open(&view, List::Drives, cx);
    cx.simulate_click(point(px(600.), px(500.)), gpui::Modifiers::default());
    assert!(!is_open(&view, cx));
    assert_eq!(spot(&view, cx), Some(Spot::Drives));
}

#[gpui::test]
fn an_empty_list_says_so(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_resize(size(px(760.), px(640.)));
    open(&view, List::Pinned, cx);
    assert!(named("Nothing here yet", cx).is_some());
}

#[gpui::test]
fn free_space_is_shown_when_wanted_and_always_spoken(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_resize(size(px(1440.), px(900.)));
    let has_space = |cx: &mut VisualTestContext| {
        spoken(cx).iter().any(|node| node["label"].as_str().is_some_and(|label| label.contains(" free of ")))
    };
    until(cx, has_space);
    cx.update(|_, cx| Backend::engine(cx).settings.change(|settings| settings.show_free_space = false)).unwrap();
    assert!(has_space(cx));
    // The progress of a copy has its place above Settings.
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let _ = view.sidebar(vec![div().into_any_element()], cx);
        });
    });
}
