//! The panel with the real engine and real files. Nothing here uses the Recycle Bin.

use std::{fs, time::Instant};

use backend_engine::operations::{Failure, Progress};
use gpui::{TestAppContext, px};

use super::{
    test_place::{Folder, Test},
    *,
};
use crate::app::Command;

#[gpui::test]
fn quick_work_shows_nothing_and_can_be_undone_from_the_history(cx: &mut TestAppContext) {
    let place = Folder::new();
    let old = place.file("old.txt", "text");
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Rename { item: old, name: "new.txt".into() });
    test.until("undo is possible", |view| view.can_undo());
    assert_eq!(place.read("new.txt"), "text");
    assert!(!test.shows("transfers-panel"));
    // Somebody who hears the window learns that it is done, although nothing is shown.
    let said = test.view.read_with(test.cx, |view, _| view.said.clone());
    let heard = test.heard();
    assert!(said.starts_with("Done: ") && heard.contains(&*said), "{said}: {heard}");

    test.view.update_in(test.cx, |view, window, cx| view.show_history(window, cx));
    assert!(test.shows("transfers-history"));
    test.click("transfers-history-action-0");
    test.until("redo is possible", |view| view.can_redo() && !view.can_undo());
    assert_eq!((place.read("old.txt"), place.read("new.txt")), ("text".into(), "nothing".into()));
    test.click("transfers-history-action-0");
    test.until("undo is possible again", |view| view.can_undo());
    assert_eq!(place.read("new.txt"), "text");
    test.click("transfers-history-close");
    assert!(!test.shows("transfers-history") && !test.shows("transfers-panel") && !test.shows("transfers-card"));

    // The panel has the newest work too.
    test.view.update(test.cx, |view, cx| view.show_panel(Panel::Asked, cx));
    let heard = test.heard();
    assert!(heard.contains("Renamed old.txt. Just now") && heard.contains("Undo: Renamed old.txt"), "{heard}");
    test.press("tab");
    test.press("escape");
    assert!(!test.shows("transfers-panel"));
}

#[gpui::test]
fn a_new_folder_is_shown_to_the_user(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    let inside = place.folder("here");
    let shown = Rc::new(std::cell::RefCell::new(Vec::new()));
    let made = shown.clone();
    let view = test.view.clone();
    let _listening = test
        .cx
        .update(|_, cx| cx.subscribe(&view, move |_, ended: &Ended, _| made.borrow_mut().extend(ended.made.clone())));
    test.start(FileWork::NewFolder { inside: inside.clone() });
    test.ended();
    test.start(FileWork::NewFile { inside: inside.clone() });
    test.ended();
    assert_eq!(*shown.borrow(), ["New folder", "New file.txt"].map(|name| inside.join(name)));
    assert!(inside.join("New folder").is_dir() && inside.join("New file.txt").is_file());
}

#[gpui::test]
fn running_work_shows_how_far_it_is_and_can_be_cancelled(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (from, to) = (place.file("from/a.txt", "new"), place.file("to/a.txt", "old!"));
    let mut test = Test::new(&place, cx);
    // An open question keeps it running for as long as we look.
    test.start(FileWork::Copy { items: vec![from], to: to.parent().unwrap().into() });
    test.until("the question", |view| view.works[0].conflict.is_some());
    assert!(!test.shows("transfers-card"));
    test.cx.executor().advance_clock(SHOW_AFTER);
    test.cx.run_until_parked();
    assert!(test.shows("transfers-card") && !test.shows("transfers-panel"));
    // Escape only puts the question off.
    test.press("escape");
    assert!(!test.shows("transfers-conflict") && test.shows("transfers-work"));
    assert!(test.heard().contains("Waiting for your answer"));
    test.click("transfers-answer");
    assert!(test.shows("transfers-conflict") && !test.shows("transfers-answer"));
    test.press("escape");
    test.view.update_in(test.cx, |view, window, cx| {
        view.panel = Panel::Closed;
        view.work(0).unwrap().conflict.take().unwrap().free(window, cx);
        cx.notify();
    });
    test.click("transfers-card");
    assert!(test.shows("transfers-work"));

    let progress = Progress {
        items_done: 3,
        items_total: 5,
        bytes_done: 6 << 30,
        bytes_total: 10 << 30,
        speed: 112 << 20,
        left: Some(Duration::from_secs(110)),
    };
    test.view.update_in(test.cx, |view, window, cx| view.heard(0, Event::Progress(progress), Some(window), cx));
    let heard = test.heard();
    assert!(heard.contains("Copying a.txt to to. 6.0 GB of 10 GB, about 2 min left"), "{heard}");
    assert!(heard.contains("Copying to to, 60%"), "{heard}");
    assert!(heard.contains("112 MB/s") && heard.contains("Cancel: Copying a.txt to to"), "{heard}");
    // More progress changes what is there. It adds nothing that would be read again.
    let named = |test: &mut Test| {
        let names = test.names_of(&["Group", "Status", "Alert", "Label"]);
        names.into_iter().filter(|name| name.contains("Copying")).collect::<Vec<_>>()
    };
    let once = named(&mut test);
    // The row, and the words spoken when it showed up.
    assert_eq!(once.len(), 2, "{once:?}");
    for items_done in [4, 5] {
        let progress = Progress { items_done, bytes_done: items_done << 31, ..progress };
        test.view.update_in(test.cx, |view, window, cx| view.heard(0, Event::Progress(progress), Some(window), cx));
        let now = named(&mut test);
        assert!(now.len() == 2 && now[0] == once[0] && now[1] != once[1], "{now:?}");
    }
    let cancel = test.cx.debug_bounds("transfers-close").unwrap();
    assert!(cancel.size.width >= px(28.) && cancel.size.height >= px(28.));

    test.view.update_in(test.cx, |view, window, cx| view.close(0, window, cx));
    assert_eq!(test.view.read_with(test.cx, |view, _| words::detail(&view.works[0])), "Stopping");
    test.ended();
    assert!(!test.shows("transfers-card") && !test.shows("transfers-work"));
    assert_eq!(place.read("to/a.txt"), "old!");
}

#[gpui::test]
fn failed_items_are_named_and_can_be_tried_again(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (first, second) = (place.file("from/a.txt", "a"), place.file("from/b.txt", "b"));
    let to = place.folder("to");
    let mut test = Test::new(&place, cx);
    fs::remove_file(&second).unwrap();
    test.start(FileWork::Copy { items: vec![first, second], to });
    test.ended();
    let heard = test.heard();
    assert!(
        heard.contains("b.txt did not work. It is no longer there.") && heard.contains("Something to look at"),
        "{heard}"
    );
    assert_eq!(place.read("to/a.txt"), "a");
    let said = test.names_of(&["Group", "Status", "Alert", "ListItem", "Label"]);
    assert_eq!(
        said.iter().filter(|name| name.contains("b.txt")).count(),
        2,
        "an error is shown once and spoken once: {said:?}"
    );

    place.file("from/b.txt", "b");
    test.click("transfers-retry");
    test.ended();
    assert_eq!(place.read("to/b.txt"), "b");
    assert!(!test.shows("transfers-panel"));
}

#[gpui::test]
fn a_file_that_was_there_already_is_told_for_a_moment(cx: &mut TestAppContext) {
    let place = Folder::new();
    let item = place.file("from/a.txt", "same");
    place.file("to/a.txt", "same");
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Copy { items: vec![item], to: place.folder("to") });
    test.ended();
    assert!(test.heard().contains("1 file was already there."));
    assert!(!test.shows("transfers-card"));
    test.cx.executor().advance_clock(MINOR);
    test.cx.run_until_parked();
    assert!(!test.shows("transfers-panel"));
}

#[gpui::test]
fn a_refused_name_is_explained_without_a_useless_retry(cx: &mut TestAppContext) {
    let place = Folder::new();
    let item = place.file("a.txt", "a");
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Rename { item, name: "what?.txt".into() });
    test.ended();
    let heard = test.heard();
    assert!(heard.contains("A name cannot have any of these"), "{heard}");
    assert!(!test.shows("transfers-retry"));
    test.click("transfers-close");
    assert!(!test.shows("transfers-panel"));
}

#[gpui::test]
fn many_failures_are_drawn_quickly(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (from, to) = (place.file("from/a.txt", "new"), place.file("to/a.txt", "old!"));
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Copy { items: vec![from], to: to.parent().unwrap().into() });
    test.until("the question", |view| view.works[0].conflict.is_some());
    let failure = |number| Failure { path: format!(r"C:\made up\{number}.txt").into(), to: None, code: "in_use" };
    test.view.update_in(test.cx, |view, window, cx| {
        view.close_question(0, window, cx);
        view.show_panel(Panel::Asked, cx);
    });
    let failures = (0..100_000).map(failure).collect();
    test.view.update_in(test.cx, |view, window, cx| view.heard(0, Event::Failed(failures), Some(window), cx));
    test.draw();
    // The best of a few, because other programs can hold up a single frame.
    let frames = (0..5).map(|_| {
        let started = Instant::now();
        test.view.update(test.cx, |_, cx| cx.notify());
        test.cx.update(|window, cx| window.draw(cx).clear(cx));
        started.elapsed()
    });
    let time = frames.min().unwrap();
    println!("one frame with 100,000 failures: {time:?}");
    // Without optimisation, so far more than the 16 ms of the real program.
    assert!(time < Duration::from_millis(100), "{time:?}");
    let heard = test.heard();
    assert!(!heard.contains("99999.txt"));
}

#[gpui::test]
fn a_damaged_history_is_told_once(cx: &mut TestAppContext) {
    let place = Folder::new();
    place.file("data/app.db", &"this is no database ".repeat(500));
    let mut test = Test::new(&place, cx);
    test.until("the message", |view| !view.notices.is_empty());
    let heard = test.heard();
    assert!(
        heard.contains("The undo history was damaged and starts again") && heard.contains("app.db.damaged"),
        "{heard}"
    );
    let item = place.file("a.txt", "a");
    test.start(FileWork::Rename { item, name: "b.txt".into() });
    test.until("undo is possible", |view| view.can_undo());
    assert_eq!(test.view.read_with(test.cx, |view, _| view.notices.len()), 1);
}

#[gpui::test]
fn a_drop_with_alt_makes_a_shortcut(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Link { items: vec![place.file("a.txt", "a")], to: place.folder("to") });
    test.ended();
    assert!(place.0.join("to/a.txt.lnk").exists());
    assert_eq!(place.read("a.txt"), "a");
}

#[gpui::test]
fn copied_content_becomes_a_file_with_a_name_in_the_language(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Paste { inside: place.0.clone(), content: Content::Text(b"words".into()) });
    test.ended();
    assert_eq!(place.read("New text.txt"), "words");
}

#[gpui::test]
fn the_history_is_cleared_after_a_yes(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Gather(vec![place.file("a.txt", "a"), place.file("b.txt", "b")]));
    test.ended();
    test.until("undo is possible", |view| view.can_undo());
    assert_eq!(place.read("New folder/a.txt"), "a");
    test.view.update_in(test.cx, |view, window, cx| view.show_history(window, cx));
    test.draw();
    assert!(test.heard().contains("into a new folder"));
    for answer in ["transfers-no", "transfers-yes"] {
        assert!(test.view.read_with(test.cx, |view, _| view.can_undo()));
        test.click("transfers-history-clear");
        test.click(answer);
        assert!(test.shows("transfers-history"));
    }
    test.until("the history is empty", |view| !view.can_undo());
    assert!(!test.shows("transfers-history-clear"));
    assert_eq!(place.read("New folder/b.txt"), "b");
}

#[gpui::test]
fn a_drive_that_is_gone_or_full_gets_a_dialog(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    let progress = Progress { items_done: 41, items_total: 214, ..Default::default() };
    for (code, words) in [("drive_gone", "The drive was removed"), ("disk_full", "Not enough room on the drive")] {
        // A name that Windows refuses ends at once and changes nothing.
        test.start(FileWork::Rename { item: place.file("a.txt", "a"), name: "b.txt".into() });
        let id = test.view.read_with(test.cx, |view, _| view.works[0].id);
        let summary = Summary { problem: Some(code), ..Default::default() };
        test.view.update_in(test.cx, |view, window, cx| {
            // Only what the test says counts.
            view.work(id).unwrap()._readers = [gpui::Task::ready(()), gpui::Task::ready(())];
            view.heard(id, Event::Progress(progress), Some(window), cx);
            view.heard(id, Event::Finished(summary), Some(window), cx);
        });
        let heard = test.heard();
        assert!(heard.contains(words) && heard.contains("41 of 214 items are done."), "{heard}");
        if code == "disk_full" {
            test.click("transfers-go-on");
            assert!(matches!(test.asked.borrow().as_slice(), [Command::OpenSettingsPage(_)]));
            // It can still be tried again.
            assert!(test.shows("transfers-retry"));
        } else {
            test.click("transfers-give-up");
            assert!(!test.shows("transfers-panel"));
        }
    }
}
