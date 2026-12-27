//! The questions: conflicts, and the ones before something is lost.

use std::fs;

use backend_engine::media::Picture;
use gpui::{TestAppContext, px};

use super::{
    conflict::to_image,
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
        "Replace with incoming",
        "Keep both, add a number",
        "Skip this one",
        "Keep only the newer one",
        "Do the same for the rest",
    ] {
        assert!(heard.contains(text), "{text} is missing in {heard}");
    }
    for name in ["transfers-replace", "transfers-keep-both", "transfers-skip", "transfers-newer", "transfers-same"] {
        assert!(test.cx.debug_bounds(name).unwrap().size.height >= px(28.), "{name} is too small");
    }
    test.click("transfers-keep-both");
    test.ended();
    assert_eq!((place.read("to/0.txt"), place.read("to/0 (2).txt")), ("old".into(), "incoming".into()));
    assert!(!test.shows("transfers-panel"));
}

#[gpui::test]
fn one_answer_can_count_for_the_rest(cx: &mut TestAppContext) {
    let place = Folder::new();
    let mut test = conflicts(&place, 5, cx);
    assert!(test.heard().contains("is already there, and 4 more to decide"));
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
        assert!(heard.contains("Delete a.txt for good?") && heard.contains("This cannot be undone."), "{heard}");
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
    let steps = confirm::steps(&Question::EmptyRecycleBin);
    assert_eq!((steps.len(), steps[0].title.as_str()), (1, "Empty the Recycle Bin?"));
}

#[gpui::test]
fn pictures_keep_their_colours(cx: &mut TestAppContext) {
    let pixels = vec![1, 2, 3, 255, 10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 0];
    let picture = Picture { width: 2, height: 2, pixels: pixels.clone() };
    let svg = cx.update(|cx| cx.svg_renderer());
    let image = to_image(&picture).unwrap().to_image_data(svg).unwrap();
    assert_eq!(image.as_bytes(0).unwrap(), pixels);
    assert!(to_image(&Picture { width: 3, height: 2, pixels }).is_none());
}
