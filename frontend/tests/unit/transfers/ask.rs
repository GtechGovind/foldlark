//! The questions: conflicts, and the ones before something is lost.

use std::{fs, os::windows::fs::OpenOptionsExt};

use gpui::{TestAppContext, px};

use super::{
    test_place::{Folder, Test},
    *,
};

/// Copies `count` files onto others with the same names, and waits for the question.
fn conflicts<'a>(place: &Folder, count: usize, cx: &'a mut TestAppContext) -> Test<'a> {
    let items = (0..count).map(|number| place.file(&format!("from/{number}.txt"), "incoming")).collect();
    (0..count).for_each(|number| _ = place.file(&format!("to/{number}.txt"), "old"));
    let mut test = Test::new(place, cx);
    test.start(FileWork::Copy { items, to: place.folder("to") });
    question(&mut test);
    test
}

fn question(test: &mut Test) {
    test.until("the question", |view| view.works[0].conflict.is_some());
}

fn dialog(test: &mut Test) {
    test.until("the dialog", |view| view.works[0].dialog.is_some());
}

#[gpui::test]
fn a_conflict_shows_both_sides_and_every_answer(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = conflicts(&place, 1, cx);
    let heard = test.heard();
    for text in [
        "0.txt is already there",
        "Coming in",
        "Already there",
        "8 bytes",
        "3 bytes",
        "Changed just now",
        "Replace",
        "Keep both",
        "Skip",
        "Keep newer",
        "Cancel",
    ] {
        assert!(heard.contains(text), "{text} is missing in {heard}");
    }
    // There are no others.
    assert!(!test.shows("transfers-same"));
    for name in ["transfers-replace", "transfers-keep-both", "transfers-skip", "transfers-newer", "transfers-stop"] {
        assert!(test.cx.debug_bounds(name).unwrap().size.height >= px(28.), "{name} is too small");
    }
    test.click("transfers-keep-both");
    test.ended();
    assert_eq!((place.read("to/0.txt"), place.read("to/0 (2).txt")), ("old".into(), "incoming".into()));
    assert!(!test.shows("transfers-panel"));
}

#[gpui::test]
fn both_files_stand_side_by_side_with_their_pictures(cx: &mut TestAppContext) {
    let place = Folder::new();
    let draw = |name: &str, side: u32| {
        let path = place.file(name, "");
        image::RgbImage::from_pixel(side, side, image::Rgb([200, 80, 40])).save(&path).unwrap();
        path
    };
    let (from, _) = (draw("from/a.png", 64), draw("to/a.png", 200));
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Copy { items: vec![from], to: place.folder("to") });
    question(&mut test);
    test.until("both pictures", |view| {
        view.works[0].conflict.as_ref().is_some_and(|asked| asked.pictures.iter().all(Option::is_some))
    });
    let sides = ["transfers-side-0", "transfers-side-1"].map(|name| test.cx.debug_bounds(name).unwrap());
    assert!(sides[0].right() < sides[1].left() && sides[0].top() == sides[1].top(), "{sides:?}");
    assert_eq!(sides[0].size, sides[1].size);
    test.click("transfers-skip");
    test.ended();
}

#[gpui::test]
fn one_answer_can_count_for_the_rest(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = conflicts(&place, 5, cx);
    assert!(test.heard().contains("Do the same for 4 more"));
    test.click("transfers-same");
    test.click("transfers-skip");
    test.ended();
    assert_eq!(fs::read_dir(place.0.join("to")).unwrap().count(), 5);
    assert_eq!(place.read("to/4.txt"), "old");
}

#[gpui::test]
fn a_double_click_answers_only_one_question(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = conflicts(&place, 2, cx);
    let at = test.cx.debug_bounds("transfers-skip").unwrap().center();
    test.cx.simulate_click(at, gpui::Modifiers::default());
    question(&mut test);
    test.cx.simulate_event(gpui::MouseDownEvent {
        position: at,
        button: gpui::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    test.cx.simulate_event(gpui::MouseUpEvent {
        position: at,
        button: gpui::MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    assert!(test.shows("transfers-conflict"));
    test.click("transfers-skip");
    test.ended();
}

#[gpui::test]
fn deleting_for_good_asks_and_the_safe_button_has_the_focus(cx: &mut TestAppContext) {
    let place = Folder::new();
    let item = place.file("a.txt", "a");
    let mut test = Test::new(&place, cx);
    for key in ["enter", "space", "escape"] {
        test.start(FileWork::Delete { items: vec![item.clone()], forever: true });
        dialog(&mut test);
        let heard = test.heard();
        assert!(heard.contains("Delete a.txt for good?") && heard.contains("It cannot come back."), "{heard}");
        test.press(key);
        test.ended();
        assert_eq!(place.read("a.txt"), "a", "{key}");
        assert!(!test.shows("transfers-yes"), "{key}");
    }
    test.start(FileWork::Delete { items: vec![item], forever: true });
    dialog(&mut test);
    // The other button is one Tab away.
    test.press("tab");
    test.press("enter");
    test.ended();
    assert_eq!(place.read("a.txt"), "nothing");
    assert!(!test.shows("transfers-yes"));
}

#[gpui::test]
fn nothing_is_told_as_running_before_the_answer(cx: &mut TestAppContext) {
    let place = Folder::new();
    let items = vec![place.file("a.txt", "a"), place.file("b.txt", "b")];
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Delete { items, forever: true });
    dialog(&mut test);
    test.cx.executor().advance_clock(SHOW_AFTER);
    test.until("it would be shown", |view| view.works[0].shown);
    assert!(!test.shows("transfers-card"));
    assert!(test.heard().contains("They cannot come back."));
    test.click("transfers-no");
    test.ended();
}

#[gpui::test]
fn a_dangerous_delete_asks_twice(cx: &mut TestAppContext) {
    let place = Folder::new();
    let folder = place.folder("many");
    (0..1_001).for_each(|number| fs::write(folder.join(number.to_string()), "").unwrap());
    let mut test = Test::new(&place, cx);
    let work = FileWork::Delete { items: vec![folder.clone()], forever: true };
    for last in ["transfers-no", "transfers-yes"] {
        test.start(work.clone());
        dialog(&mut test);
        test.click("transfers-yes");
        assert!(folder.exists());
        let heard = test.heard();
        assert!(heard.contains("Are you really sure?") && heard.contains("more than 1,000 items"), "{heard}");
        assert!(!heard.contains("Delete many for good?"), "{heard}");
        test.click(last);
        test.ended();
        assert_eq!(folder.exists(), last == "transfers-no");
    }
}

#[test]
fn a_sync_says_where_deleted_files_go() {
    let step = |count, kept| confirm::sync_step("C:\\b.txt".into(), count, kept);
    let (one, many, kept) = (step(1, None), step(2, None), step(2, Some("Kept")));
    assert_eq!((&*one.title, &*one.meaning), ("Delete b.txt?", "It goes to the Recycle Bin."));
    assert_eq!((&*many.title, &*many.meaning), ("Delete 2 items?", "They go to the Recycle Bin."));
    assert_eq!(kept.meaning, "Where there is no Recycle Bin, deleted files go to the folder \"Kept\".");
}

#[gpui::test]
fn undo_asks_before_it_makes_a_folder_again(cx: &mut TestAppContext) {
    let place = Folder::new();
    let item = place.file("old/a.txt", "a");
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Move { items: vec![item], to: place.folder("new") });
    test.until("undo is possible", |view| view.can_undo());
    fs::remove_dir(place.0.join("old")).unwrap();
    test.start(FileWork::Undo);
    dialog(&mut test);
    assert!(test.heard().contains("The folder old is gone"));
    test.click("transfers-yes");
    test.ended();
    assert_eq!(place.read("old/a.txt"), "a");
}

/// Only the words are looked at. Doing it for real would touch the user's own Recycle Bin.
#[test]
fn emptying_the_recycle_bin_asks_first() {
    let steps = confirm::steps(&Question::EmptyRecycleBin(None));
    assert_eq!((steps.len(), steps[0].title.as_str()), (1, "Empty the Recycle Bin?"));
    let steps = confirm::steps(&Question::EmptyRecycleBin(Some(r"D:\".into())));
    assert_eq!(steps[0].title, "Empty the Recycle Bin of D:?");
}

#[gpui::test]
fn a_small_window_shows_every_answer(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = conflicts(&place, 2, cx);
    for (width, height) in [(1200., 800.), (640., 560.)] {
        test.cx.simulate_resize(gpui::size(px(width), px(height)));
        test.draw();
        let card = test.cx.debug_bounds("transfers-conflict").unwrap();
        for name in ["transfers-replace", "transfers-skip", "transfers-newer", "transfers-same", "transfers-stop"] {
            let button = test.cx.debug_bounds(name).unwrap();
            assert!(button.left() >= card.left() && button.right() <= card.right(), "{name} at {width}");
            assert!(button.bottom() <= card.bottom() && button.bottom() <= px(height), "{name} at {width}");
        }
    }
    // The way out of all of them.
    test.click("transfers-stop");
    test.ended();
    assert!(!test.shows("transfers-conflict"));
    assert_eq!(place.read("to/0.txt"), "old");
}

#[gpui::test]
fn retry_of_an_undo_never_takes_back_newer_work(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (one, two) = (place.file("a/one.txt", "one"), place.file("a/two.txt", "two"));
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Move { items: vec![one], to: place.folder("b") });
    test.until("undo is possible", |view| view.can_undo());
    let busy = fs::File::options().read(true).share_mode(1).open(place.0.join("b/one.txt")).unwrap();
    test.start(FileWork::Undo);
    test.ended();
    assert!(test.shows("transfers-retry"));
    drop(busy);
    test.start(FileWork::Rename { item: two, name: "new.txt".into() });
    test.ended();
    test.click("transfers-retry");
    test.ended();
    assert_eq!((place.read("a/one.txt"), place.read("a/new.txt")), ("one".into(), "two".into()));
}
