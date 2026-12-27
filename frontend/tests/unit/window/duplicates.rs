//! The page that finds duplicates.

use backend_core::navigation::{Place, Tool};
use gpui::TestAppContext;

use super::{
    tests::{go, messages, place, run, start, until},
    tests_tags::{click, hears, until_done},
};
use crate::app::{self, Command};

#[gpui::test]
fn copies_are_found_chosen_and_deleted_but_one(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    let deep = folder.make(r"in\deep");
    let (a, b, other) = (inside.join("a.txt"), deep.join("b.txt"), inside.join("other.txt"));
    for (path, text) in [(&a, "same"), (&b, "same"), (&other, "else")] {
        std::fs::write(path, text).unwrap();
    }
    // The real Recycle Bin is not for tests.
    cx.update(|_, cx| app::change_settings(|settings| settings.use_recycle_bin = false, cx));
    go(&view, &inside, cx);
    run(&view, Command::Action(backend_core::actions::ActionId::FindDuplicates), cx);
    let page = Place::Tool(Tool::Duplicates(inside.clone()));
    assert_eq!(place(&view, cx), page);
    until(cx, |cx| cx.debug_bounds("tool-run").is_some());
    // Nothing is chosen for the user.
    assert!(!hears("a.txt, Goes", cx));
    // With the keys: the second file goes, and then the first one has to stay.
    cx.simulate_keystrokes("down space");
    until(cx, |cx| hears("b.txt, Goes", cx));
    cx.simulate_keystrokes("up space");
    assert!(!hears("a.txt, Goes", cx));
    // A message says why.
    assert_eq!(messages(cx), 1);

    click("tool-run", cx);
    until(cx, |cx| cx.debug_bounds("transfers-yes").is_some());
    click("transfers-yes", cx);
    until_done(cx, |cx| hears("No duplicates here", cx));
    assert!(a.exists() && !b.exists() && other.exists());
    // Enter shows a file in its folder, and Back finds the page as it was.
    cx.simulate_keystrokes("alt-left");
    assert_eq!(place(&view, cx), Place::Folder(inside));
    cx.simulate_keystrokes("alt-right");
    assert_eq!(place(&view, cx), page);
    assert!(hears("No duplicates here", cx));
}
