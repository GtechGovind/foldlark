//! Splitting a file and joining its parts, in a window with real files.

use std::fs;

use backend_core::{actions::ActionId, navigation::Place};
use gpui::TestAppContext;

use crate::{
    app::Command,
    window::tests::{go, messages, run, selected, start, until},
};

#[gpui::test]
fn a_selected_file_is_split_and_only_one_at_a_time(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    let bytes = vec![7; 10 * 1024 * 1024 + 1];
    fs::write(inside.join("a.bin"), &bytes).unwrap();
    go(&view, &inside, cx);
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a");
        selected(&view, cx).len() == 1
    });
    run(&view, Command::Action(ActionId::SplitInto10Mb), cx);
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a");
        selected(&view, cx).len() == 4
    });
    assert_eq!(fs::read(inside.join("a.bin.002")).unwrap(), [7]);
    let before = messages(cx);
    run(&view, Command::Action(ActionId::JoinParts), cx);
    assert!(messages(cx) > before);
    assert_eq!(fs::read_dir(&inside).unwrap().count(), 4);
}
