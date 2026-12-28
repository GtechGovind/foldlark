use std::fs;

use backend_core::navigation::Place;
use gpui::{TestAppContext, VisualTestContext, px, size as area};

use super::{
    super::tests::{spoken, start, until},
    *,
};

/// Goes on with the time, because news from the drive may start the adding once more.
fn until_added(cx: &mut VisualTestContext, done: impl Fn(&mut VisualTestContext) -> bool) {
    until(cx, |cx| {
        cx.executor().advance_clock(REST * 2);
        cx.run_until_parked();
        done(cx)
    });
}

fn says(text: &str, cx: &mut VisualTestContext) -> bool {
    spoken(cx).iter().any(|node| node["label"].as_str().is_some_and(|label| label.contains(text)))
}

#[test]
fn numbers_that_are_not_final_say_so() {
    assert!(lines(&Added::default(), false).is_empty());
    let sum = Sum { files: 1, folders: 2, size: 2048, on_disk: 4096, unread: 3 };
    let text = |is_done| lines(&Added { sum, is_done }, false).into_iter().map(|(_, text)| text).collect::<Vec<_>>();
    assert_eq!(text(true), ["2.0 KB", "4.0 KB", "1 file, 2 folders", "3"]);
    assert_eq!(text(false)[..2], ["2.0 KB so far", "4.0 KB so far"]);
    // One folder does not hold itself.
    assert_eq!(lines(&Added { sum, is_done: true }, true)[2].1, "1 file, 1 folder");
}

#[gpui::test]
fn many_items_and_a_folder_are_added_up_but_not_behind_a_closed_panel(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let one = folder.0.join("one");
    fs::create_dir_all(one.join("deep").join("deeper")).unwrap();
    fs::write(one.join("deep").join("deeper").join("a.txt"), vec![b'a'; 3000]).unwrap();
    fs::write(one.join("b.txt"), vec![b'b'; 72]).unwrap();
    let selected =
        |cx: &mut VisualTestContext| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).selected);
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown == 2));

    // Too small for the panel, so nobody adds.
    cx.simulate_resize(area(px(900.), px(700.)));
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(selected(cx), 2);
    cx.executor().advance_clock(REST * 2);
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(view.together.of.is_none() && view.together._job.is_none()));

    cx.simulate_resize(area(px(1440.), px(900.)));
    until_added(cx, |cx| says("2 selected, Size 3.0 KB", cx) && says("2 files, 2 folders", cx));

    let pane = view.read_with(cx, |view, _| view.active_pane().unwrap().shown_folder().unwrap().clone());
    pane.update(cx, |folder, cx| folder.select_name("deep".into(), false, cx));
    until(cx, |cx| selected(cx) == 1);
    until_added(cx, |cx| says("deep, Type", cx) && says("1 file, 1 folder", cx));
}
