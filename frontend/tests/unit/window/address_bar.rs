use backend_core::navigation::{Place, Tool};
use gpui::{TestAppContext, VisualTestContext};

use super::{place_named, typed_parts};
use crate::window::tests::{place, start, until};

#[test]
fn a_typed_path_is_a_folder_and_the_start_of_a_name() {
    let parts = |text| typed_parts(text).map(|(folder, start)| (folder.to_string_lossy().into_owned(), start));
    assert_eq!(parts(r"D:\Pho"), Some((r"D:\".into(), "pho".into())));
    assert_eq!(parts(r"D:\Photos\"), Some((r"D:\Photos".into(), String::new())));
    assert_eq!(parts("D:/Photos/20"), Some((r"D:\Photos".into(), "20".into())));
    assert_eq!(parts("Photos"), None);
}

#[gpui::test]
fn typing_offers_folders_and_goes_to_the_chosen_one(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    for name in ["apple", "april", "banana"] {
        folder.make(name);
    }
    cx.simulate_keystrokes("ctrl-l");
    // On Home there is no head, so the box has the top of the sheet for itself.
    assert!(cx.debug_bounds("address").is_some());
    let shown = |cx: &mut VisualTestContext| cx.update(|_, cx| view.update(cx, |view, cx| view.suggested(cx).len()));
    cx.simulate_input(&format!(r"{}\ap", folder.0.display()));
    until(cx, |cx| shown(cx) == 2);
    cx.simulate_keystrokes("down down enter");
    until(cx, |cx| place(&view, cx) == Place::Folder(folder.0.join("april")));
    cx.run_until_parked();
    assert!(cx.debug_bounds("address").is_none());
    cx.simulate_keystrokes("ctrl-l escape");
    assert!(cx.debug_bounds("address").is_none());
}

#[test]
fn places_are_found_by_the_name_they_have_on_screen() {
    assert_eq!(place_named(" this pc "), Some(Place::Tool(Tool::ThisPc)));
    assert_eq!(place_named("Recycle Bin"), Some(Place::RecycleBin));
    assert_eq!(place_named("Control Panel"), Some(Place::Tool(Tool::ControlPanel)));
    assert_eq!(place_named("Photos"), None);
}

#[gpui::test]
fn names_can_be_typed_as_addresses(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    let go = |cx: &mut VisualTestContext, text: &str| {
        cx.simulate_keystrokes("ctrl-l");
        cx.simulate_input(text);
        cx.simulate_keystrokes("enter");
    };
    go(cx, "Libraries");
    until(cx, |cx| place(&view, cx) == Place::Tool(Tool::Libraries));
    go(cx, "%SystemRoot%");
    let windows = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    until(cx, |cx| place(&view, cx) == Place::Folder(windows.clone()));
    // What cannot be found stays in the box, so that it can be put right.
    go(cx, "shell:NoSuchPlaceAnywhere");
    cx.run_until_parked();
    assert!(cx.debug_bounds("address").is_some());
    assert_eq!(place(&view, cx), Place::Folder(windows));
}

#[gpui::test]
fn a_copied_path_is_one_key_press_away_until_something_is_typed(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("here")));
    let copied = folder.make("copied");
    let offer = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("ctrl-l");
        view.update(cx, |view, cx| view.offer_copied(copied.clone(), cx));
        cx.run_until_parked();
    };
    offer(cx);
    assert!(cx.debug_bounds("suggestion-0").is_some());
    // Typing means another place.
    cx.simulate_input("x");
    assert!(view.read_with(cx, |view, _| view.address.copied.is_none()));
    cx.simulate_keystrokes("escape");
    offer(cx);
    cx.simulate_keystrokes("enter");
    until(cx, |cx| place(&view, cx) == Place::Folder(copied.clone()));
    // Nobody needs an offer to stay, and nothing is kept once the box is gone.
    offer(cx);
    assert!(view.read_with(cx, |view, _| view.address.copied.is_none()));
}
