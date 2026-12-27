//! The panel with the real engine and real files. Nothing here uses the Recycle Bin.

use std::{fs, time::Instant};

use gpui::{TestAppContext, px};

use super::{
    test_place::{Folder, Test},
    *,
};

#[gpui::test]
fn quick_work_shows_nothing_and_can_be_undone_from_the_history(cx: &mut TestAppContext) {
    let place = Folder::new();
    let old = place.file("old.txt", "text");
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Rename { item: old, name: "new.txt".into() });
    test.until("undo is possible", |view| view.can_undo());
    assert_eq!(place.read("new.txt"), "text");
    assert!(!test.shows("transfers-panel"));

    test.view.update_in(test.cx, |view, window, cx| view.show_history(window, cx));
    assert!(test.shows("transfers-history"));
    test.click("transfers-history-action-0");
    test.until("redo is possible", |view| view.can_redo() && !view.can_undo());
    assert_eq!((place.read("old.txt"), place.read("new.txt")), ("text".into(), "nothing".into()));
    test.click("transfers-history-action-0");
    test.until("undo is possible again", |view| view.can_undo());
    assert_eq!(place.read("new.txt"), "text");
    test.view.update_in(test.cx, |view, window, cx| view.show_history(window, cx));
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
    assert!(!test.shows("transfers-work"));
    test.cx.executor().advance_clock(SHOW_AFTER);
    test.cx.run_until_parked();
    assert!(test.shows("transfers-work"));

    let progress = Progress {
        items_done: 3,
        items_total: 5,
        bytes_done: 6 << 30,
        bytes_total: 10 << 30,
        speed: 112 << 20,
        left: Some(Duration::from_secs(110)),
    };
    test.view.update_in(test.cx, |view, window, cx| view.heard(0, Event::Progress(progress), window, cx));
    let heard = test.heard();
    assert!(heard.contains("Copying a.txt to to. 6.0 GB of 10 GB, about 2 min left"), "{heard}");
    assert!(heard.contains("112 MB/s") && heard.contains("Cancel: Copying a.txt to to"), "{heard}");
    let cancel = test.cx.debug_bounds("transfers-close").unwrap();
    assert!(cancel.size.width >= px(28.) && cancel.size.height >= px(28.));

    test.view.update(test.cx, |view, cx| view.close(0, cx));
    assert_eq!(test.view.read_with(test.cx, |view, _| words::detail(&view.works[0])), "Stopping");
    test.ended();
    assert!(!test.shows("transfers-panel"));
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
        heard.contains("Items that did not work: 1.") && heard.contains("b.txt: It is no longer there."),
        "{heard}"
    );
    assert_eq!(place.read("to/a.txt"), "a");

    place.file("from/b.txt", "b");
    test.click("transfers-retry");
    test.ended();
    assert_eq!(place.read("to/b.txt"), "b");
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
    let failures = (0..100_000).map(failure).collect();
    test.view.update_in(test.cx, |view, window, cx| view.heard(0, Event::Failed(failures), window, cx));
    test.draw();
    let started = Instant::now();
    test.view.update(test.cx, |_, cx| cx.notify());
    test.cx.update(|window, cx| window.draw(cx).clear(cx));
    let time = started.elapsed();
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
fn links_are_refused_with_a_message(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Link { items: vec![place.file("a.txt", "a")], to: place.folder("to") });
    assert!(matches!(test.asked.borrow().as_slice(), [Command::Tell("transfers.no_links")]));
    assert_eq!(test.view.read_with(test.cx, |view, _| view.running()), 0);
}
