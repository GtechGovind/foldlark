use backend_core::navigation::Place;
use gpui::{TestAppContext, VisualTestContext};

use super::typed_parts;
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
