//! Splitting a file and joining its parts, in a window with real files.

use std::fs;

use backend_core::{actions::ActionId, navigation::Place};
use gpui::TestAppContext;

use crate::{
    app::Command,
    window::tests::{go, messages, run, start, until},
};

#[gpui::test]
fn a_selected_file_is_split_and_only_one_at_a_time(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    let bytes = vec![7; 10 * 1024 * 1024 + 1];
    fs::write(inside.join("a.bin"), &bytes).unwrap();
    go(&view, &inside, cx);
    let part = inside.join("a.bin.002");
    until(cx, |cx| {
        if !part.exists() {
            cx.simulate_keystrokes("ctrl-a");
            run(&view, Command::Action(ActionId::SplitInto10Mb), cx);
        }
        fs::read(&part).is_ok_and(|bytes| bytes == [7])
    });
    until(cx, |_| inside.join("a.bin.sha256").exists());
    // All four files are selected now. On a busy PC two of them were before, so the message can be there already.
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a");
        run(&view, Command::Action(ActionId::JoinParts), cx);
        messages(cx) > 0
    });
    assert_eq!(fs::read_dir(&inside).unwrap().count(), 4);
}
