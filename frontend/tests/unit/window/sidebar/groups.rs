use backend_core::navigation::Place;
use gpui::TestAppContext;

use super::*;
use crate::{
    app::Command,
    window::tests::{messages, place, run, spoken, start, until},
};

#[gpui::test]
fn the_first_pins_open_with_alt_and_a_number(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let paths = ["one", "two"].map(|name| folder.make(name));
    for (at, path) in paths.iter().enumerate() {
        run(&view, Command::Pin(path.clone()), cx);
        until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.pins.len() == at + 1));
    }
    cx.simulate_keystrokes("alt-2");
    assert_eq!(place(&view, cx), Place::Folder(paths[1].clone()));
    cx.simulate_keystrokes("alt-1");
    assert_eq!(place(&view, cx), Place::Folder(paths[0].clone()));
    cx.simulate_keystrokes("alt-3");
    assert_eq!((place(&view, cx), messages(cx)), (Place::Folder(paths[0].clone()), 1));
    // The keys that show the folder as a list or as icons are others.
    cx.simulate_keystrokes("ctrl-2");
    assert_eq!(place(&view, cx), Place::Folder(paths[0].clone()));
}

#[gpui::test]
fn a_new_group_gets_its_name_in_a_dialog(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let path = folder.make("one");
    run(&view, Command::Pin(path.clone()), cx);
    until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.pins.len() == 1));
    let wants = |wants, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            let heard = regroup(view.downgrade(), path.clone());
            window.defer(cx, move |window, cx| heard(wants, window, cx));
        });
        cx.run_until_parked();
    };
    wants(Grouping::Name, cx);
    // Without a name nothing happens.
    cx.simulate_keystrokes("enter");
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    cx.simulate_input("Work");
    cx.simulate_keystrokes("enter");
    until(cx, |cx| view.read_with(cx, |view, _| view.groups() == ["Work"]));
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    cx.simulate_resize(gpui::size(px(1440.), px(900.)));
    cx.run_until_parked();
    assert!(spoken(cx).iter().any(|node| node["label"] == "Work"));
    wants(Grouping::Out, cx);
    until(cx, |cx| view.read_with(cx, |view, _| view.groups().is_empty()));
}
