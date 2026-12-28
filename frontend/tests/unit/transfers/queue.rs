//! Pausing, the order of work, trouble before a copy, and work that the last run did not finish.

use backend_engine::operations::{Failure, Trouble};
use gpui::TestAppContext;

use super::{
    test_place::{Folder, Test},
    *,
};

/// Work that runs for as long as we look, because it asks something.
fn asking<'a>(place: &Folder, cx: &'a mut TestAppContext) -> Test<'a> {
    let (from, to) = (place.file("from/a.txt", "new"), place.file("to/a.txt", "old"));
    let mut test = Test::new(place, cx);
    test.start(FileWork::Copy { items: vec![from], to: to.parent().unwrap().into() });
    test.until("the question", |view| view.works[0].conflict.is_some());
    // Nobody is that quick, so by now it is in the panel.
    test.cx.executor().advance_clock(SHOW_AFTER);
    test.press("escape");
    test
}

#[gpui::test]
fn work_can_be_paused_and_goes_on(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = asking(&place, cx);
    assert!(test.heard().contains("Pause: Copying a.txt to to"));
    test.click("transfers-pause");
    test.click("transfers-answer");
    test.click("transfers-replace");
    test.until("it waits", |view| view.works[0].waiting);
    let heard = test.heard();
    assert!(heard.contains("Paused") && heard.contains("Resume: Copying a.txt to to"), "{heard}");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(place.read("to/a.txt"), "old");
    test.click("transfers-pause");
    test.ended();
    assert_eq!(place.read("to/a.txt"), "new");
}

#[gpui::test]
fn waiting_work_can_go_first(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = asking(&place, cx);
    let titles = |test: &mut Test| {
        test.view.read_with(test.cx, |view, _| view.works.iter().map(|work| work.id).collect::<Vec<_>>())
    };
    for name in ["one", "two"] {
        // Each of them asks too, so none is done before we look.
        place.file(&format!("other/{name}"), "old");
        test.start(FileWork::Copy {
            items: vec![place.file(&format!("from/{name}"), name)],
            to: place.folder("other"),
        });
    }
    test.until("both stand still", |view| view.works.iter().all(|work| work.waiting || work.conflict.is_some()));
    while test.view.read_with(test.cx, |view, _| view.works.iter().any(|work| work.dialog.is_some())) {
        test.press("escape");
    }
    // Only what is shown matters here. The order of the work itself is tested where it is made.
    test.view.update(test.cx, |view, cx| {
        for work in &mut view.works {
            (work.shown, work.waiting) = (true, work.id != 0);
        }
        cx.notify();
    });
    assert_eq!(titles(&mut test), [0, 1, 2]);
    test.click("transfers-first");
    assert_eq!(titles(&mut test), [0, 2, 1]);
}

#[gpui::test]
fn trouble_is_told_before_a_copy(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = asking(&place, cx);
    let failure =
        |number| Failure { path: format!(r"C:\made up\{number}.txt").into(), to: None, code: "file_too_large" };
    let trouble = Trouble { room: Some((5 << 30, 2 << 30)), items: (0..5).map(failure).collect() };
    test.view.update_in(test.cx, |view, window, cx| {
        view.close_question(0, window, cx);
        view.heard(0, Event::Ask(Question::Trouble(trouble)), Some(window), cx);
    });
    let heard = test.heard();
    for text in [
        "Not enough room on the drive",
        "It needs 5.0 GB, and only 2.0 GB are free.",
        "2.txt: The file is too large for this drive.",
        "And 2 more.",
        "Do the rest",
    ] {
        assert!(heard.contains(text), "{text} is missing in {heard}");
    }
    assert!(!heard.contains("3.txt"));
    test.press("enter");
    assert!(!test.shows("transfers-yes"));
}

#[gpui::test]
fn work_that_was_cut_off_can_go_on_or_be_given_up(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (from, to) = (place.file("from/a.txt", "text"), place.folder("to"));
    let task = || Task::Again { items: vec![(from.clone(), to.join("a.txt"))], moving: false };
    let mut test = Test::new(&place, cx);
    test.view.update(test.cx, |view, cx| {
        view.show_cut_off(vec![task()]);
        cx.notify();
    });
    let heard = test.heard();
    assert!(heard.contains("The app was closed in the middle of it.") && heard.contains("Go on"), "{heard}");
    test.click("transfers-close");
    assert!(!test.shows("transfers-panel"));
    assert_eq!(place.read("to/a.txt"), "nothing");
    test.view.update(test.cx, |view, cx| {
        view.show_cut_off(vec![task()]);
        cx.notify();
    });
    test.click("transfers-retry");
    test.ended();
    assert_eq!(place.read("to/a.txt"), "text");
}
