use backend_core::{actions::ActionId, navigation::Side};
use gpui::{Modifiers, TestAppContext, VisualTestContext, size};

use super::*;
use crate::{
    app::{Command, change_settings},
    window::tests::{Folder, go, messages, place, run, spoken, start, until},
};

fn middle(name: &'static str, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.run_until_parked();
    cx.debug_bounds(name).unwrap().center()
}

fn right_click(name: &'static str, cx: &mut VisualTestContext) {
    let at = middle(name, cx);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
}

#[gpui::test]
fn the_right_button_on_back_lists_the_places_before(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let paths = ["one", "two", "three"].map(|name| folder.make(name));
    for path in &paths {
        go(&view, path, cx);
    }
    right_click("back", cx);
    let names = |cx: &mut VisualTestContext| {
        let all = spoken(cx).into_iter().filter(|node| node["role"] == "MenuItem");
        let mut names: Vec<_> = all.map(|node| node["label"].as_str().unwrap_or_default().to_owned()).collect();
        names.sort();
        names
    };
    assert_eq!(names(cx), ["Home", "one", "two"]);
    // The second one is two steps back.
    cx.simulate_keystrokes("down down enter");
    assert_eq!(place(&view, cx), Place::Folder(paths[0].clone()));
    // What was ahead is still there.
    let ahead = view.update(cx, |view, cx| view.steps(true, cx).all().count());
    assert_eq!(ahead, 2);
}

#[gpui::test]
fn two_sides_change_places_with_their_selection(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| {
        folder.make("one/a");
        folder.make("one/b");
        Place::Folder(folder.make("one"))
    });
    let two = folder.make("two");
    cx.simulate_keystrokes("ctrl-u");
    assert_eq!(messages(cx), 1);
    run(&view, Command::Action(ActionId::SplitPanes), cx);
    let selected = |cx: &mut VisualTestContext| {
        let folder = view.read_with(cx, |view, _| view.active_pane().unwrap().shown_folder().cloned()).unwrap();
        folder.read_with(cx, |folder, _| folder.selected())
    };
    until(cx, |cx| {
        run(&view, Command::Action(ActionId::SelectAll), cx);
        selected(cx).len() == 2
    });
    cx.simulate_keystrokes("f6");
    go(&view, &two, cx);
    cx.simulate_keystrokes("ctrl-u");
    let side = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.active_panes().unwrap().active_side());
    assert_eq!((side(cx), place(&view, cx)), (Side::Left, Place::Folder(two)));
    cx.simulate_keystrokes("f6");
    assert_eq!((side(cx), selected(cx).len()), (Side::Right, 2));
}

#[gpui::test]
fn a_double_click_on_empty_space_goes_up_only_when_that_is_set(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    cx.simulate_resize(size(px(1440.), px(900.)));
    until(cx, |cx| view.read_with(cx, |view, cx| !view.active_pane().unwrap().facts(cx).is_loading));
    std::fs::write(folder.0.join("one/a.txt"), "a").unwrap();
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown == 1));
    let empty = gpui::point(px(700.), px(700.));
    let double = |cx: &mut VisualTestContext| {
        for click_count in [1, 2] {
            let (position, button, modifiers) = (empty, MouseButton::Left, Modifiers::none());
            cx.simulate_event(MouseDownEvent { position, modifiers, button, click_count, first_mouse: false });
            cx.simulate_event(gpui::MouseUpEvent { position, modifiers, button, click_count });
        }
    };
    double(cx);
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("one")));
    cx.update(|_, cx| change_settings(|settings| settings.empty_goes_up = true, cx));
    cx.run_until_parked();
    double(cx);
    assert_eq!(place(&view, cx), Place::Folder(folder.0.clone()));
}

/// Makes a new folder with the keyboard and types its name.
fn new_folder(name: &str, view: &gpui::Entity<MainWindow>, cx: &mut VisualTestContext) {
    run(view, Command::Action(ActionId::NewFolder), cx);
    until(cx, |cx| spoken(cx).iter().any(|node| node["label"] == "New name"));
    cx.simulate_input(name);
}

#[gpui::test]
fn a_new_folder_can_be_several_but_never_leads_out(cx: &mut TestAppContext) {
    let (folder, view, cx): (Folder, _, _) = start(cx, |folder| Place::Folder(folder.make("one")));
    let one = folder.0.join("one");
    new_folder(r"a\b\c", &view, cx);
    cx.simulate_keystrokes("enter");
    until(cx, |_| one.join(r"a\b\c").is_dir());
    assert!(!one.join("New folder").exists());
    new_folder(r"..\out", &view, cx);
    let says = |cx: &mut VisualTestContext| {
        spoken(cx).iter().any(|node| node["label"] == "A new folder can only be made inside this folder.")
    };
    assert!(says(cx));
    cx.simulate_keystrokes("enter");
    assert!(says(cx));
    cx.simulate_keystrokes("escape");
    assert!(!folder.0.join("out").exists() && one.join("New folder").is_dir());
}

#[gpui::test]
fn the_icon_of_the_folder_can_be_dragged(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let at = middle("folder-sign", cx);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at + point(px(30.), px(30.)), MouseButton::Left, Modifiers::none());
    // Windows has it now, so nothing is left hanging at the pointer.
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| cx.has_active_drag()));
    // Also while the address is typed.
    cx.update(|window, cx| view.update(cx, |view, cx| view.edit_address(window, cx)));
    middle("folder-sign", cx);
}
