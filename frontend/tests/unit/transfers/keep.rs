//! Work whose window closes, quitting during work, and the answers from Settings.

use backend_core::settings::Settings;
use gpui::TestAppContext;

use super::{
    test_place::{Folder, Test},
    *,
};

/// Starts a copy that waits for an answer.
fn waiting(place: &Folder, test: &mut Test) {
    let (from, _) = (place.file("from/a.txt", "new"), place.file("to/a.txt", "old!"));
    test.start(FileWork::Copy { items: vec![from], to: place.folder("to") });
    test.until("the question", |view| view.works[0].dialog.is_some());
}

fn close(test: &mut Test) {
    test.cx.update(|window, _| window.remove_window());
    test.cx.run_until_parked();
}

fn set(test: &mut Test, change: impl FnOnce(&mut Settings) + Send + 'static) {
    let engine = test.cx.cx.update(|cx| Backend::engine(cx));
    engine.settings.change(change).unwrap();
}

#[gpui::test]
fn work_goes_on_without_a_window_and_the_next_one_asks_its_question(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut first = Test::new(&place, cx);
    waiting(&place, &mut first);
    close(&mut first);
    assert!(first.cx.cx.update(|cx| is_working(cx) && cx.windows().is_empty()));

    let mut next = Test::window(first.cx);
    assert!(next.shows("transfers-conflict") && next.heard().contains("a.txt is already there"));
    next.click("transfers-replace");
    next.ended();
    assert_eq!(place.read("to/a.txt"), "new");
    assert!(!next.cx.cx.update(|cx| is_working(cx)));
}

#[gpui::test]
fn another_open_window_takes_the_work_over_at_once(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut first = Test::new(&place, cx);
    waiting(&place, &mut first);
    let closing = first.view.read_with(first.cx, |view, _| view.window);
    let mut other = Test::window(first.cx);
    assert!(!other.shows("transfers-conflict"));
    closing.update(other.cx, |_, window, _| window.remove_window()).unwrap();
    other.cx.run_until_parked();
    assert!(other.shows("transfers-card") && other.shows("transfers-conflict"));
    other.click("transfers-keep-both");
    other.ended();
    assert_eq!(place.read("to/a (2).txt"), "new");
}

#[gpui::test]
fn what_ends_without_a_window_is_told_only_when_it_went_wrong(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut first = Test::new(&place, cx);
    waiting(&place, &mut first);
    close(&mut first);
    let view = first.view.clone();
    let job = view.read_with(first.cx, |view, _| view.works[0].job.clone()).unwrap();
    fs_remove(&place);
    job.reply(Reply::Conflict { answer: Answer::KeepBoth, same_for_the_rest: false });
    first.wait("the end", |view| view.running() == 0);
    assert!(!first.cx.cx.update(|cx| is_working(cx)));
    let mut next = Test::window(first.cx);
    assert!(next.shows("transfers-panel") && next.shows("transfers-work"));
}

/// The copy cannot work any more.
fn fs_remove(place: &Folder) {
    std::fs::remove_file(place.0.join("from/a.txt")).unwrap();
}

#[gpui::test]
fn nobody_can_answer_a_copy_that_later_starts_cannot_reach(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    waiting(&place, &mut test);
    close(&mut test);
    test.cx.cx.update(|cx| window_closed(false, cx));
    test.wait("the end", |view| view.running() == 0);
    assert_eq!(place.read("to/a.txt"), "old!");
}

#[gpui::test]
fn quitting_during_work_asks_first(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    waiting(&place, &mut test);
    test.press("escape");
    test.cx.update(|window, cx| quit(window, cx));
    assert!(test.heard().contains("Stop the work and quit?"));
    test.click("transfers-stay");
    assert!(test.cx.update(|_, cx| is_working(cx)) && !test.shows("transfers-stay"));
    test.cx.update(|window, cx| quit(window, cx));
    test.click("transfers-quit");
    test.ended();
    assert_eq!(place.read("to/a.txt"), "old!");
}

#[gpui::test]
fn the_answer_from_settings_is_used_without_asking(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    for (same_name, name) in [
        (SameName::KeepBoth, "both"),
        (SameName::Skip, "skip"),
        (SameName::Replace, "replace"),
        (SameName::NewerOnly, "newer"),
    ] {
        set(&mut test, move |settings| settings.same_name = same_name);
        let old = place.file(&format!("{name}/a.txt"), "old!");
        let from = place.file("from/a.txt", "new");
        let later = std::fs::metadata(&old).unwrap().modified().unwrap() + Duration::from_secs(60);
        std::fs::File::options().write(true).open(&from).unwrap().set_modified(later).unwrap();
        test.start(FileWork::Copy { items: vec![from], to: place.folder(name) });
        test.until("no question", |view| {
            assert!(view.works.iter().all(|work| work.question.is_none()));
            view.running() == 0
        });
    }
    assert_eq!((place.read("both/a.txt"), place.read("both/a (2).txt")), ("old!".into(), "new".into()));
    assert_eq!(place.read("skip/a.txt"), "old!");
    assert_eq!((place.read("replace/a.txt"), place.read("newer/a.txt")), ("new".into(), "new".into()));
}

#[gpui::test]
fn deletes_ask_as_settings_say(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = Test::new(&place, cx);
    let item = place.file("a.txt", "a");
    let delete = || FileWork::Delete { items: vec![item.clone()], forever: false };
    set(&mut test, |settings| settings.ask_before_delete = true);
    test.start(delete());
    test.until("the question", |view| view.works[0].dialog.is_some());
    assert!(test.heard().contains("It goes to the Recycle Bin."));
    test.click("transfers-no");
    test.ended();

    // Without the Recycle Bin it is always asked.
    set(&mut test, |settings| (settings.ask_before_delete, settings.use_recycle_bin) = (false, false));
    test.start(delete());
    test.until("the question", |view| view.works[0].dialog.is_some());
    assert!(test.heard().contains("Delete a.txt for good?"));
    test.click("transfers-no");
    test.ended();
    assert_eq!(place.read("a.txt"), "a");
}
