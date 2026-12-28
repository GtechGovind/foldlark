//! Showing folders and staying current.

use std::{
    fs,
    time::{Duration, Instant},
};

use backend_core::{actions::ActionId, items::Item};
use backend_engine::files::FolderEvent;
use gpui::{Modifiers, PinchEvent, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase, point};

use super::tests::{Test, TestFolder, item, many, named, names, rows};
use super::*;

#[gpui::test]
fn changes_elsewhere_keep_the_selection_and_the_scroll(cx: &mut TestAppContext) {
    let mut test = Test::with(many(1000), cx);
    test.view.update(test.cx, |view, cx| {
        view.scroll_to(400. + 4.);
        cx.notify();
    });
    test.cx.run_until_parked();
    let at = point(px(60.), test.at_row(12).y);
    test.cx.simulate_click(at, Modifiers::default());
    let before = test.selected();

    // One item on top is gone and two come before the ones on screen.
    let old = many(1000);
    let mut items = (*old.items).clone();
    items.remove(0);
    items.extend([item("a.txt"), item("b.txt")]);
    let places = (0..1000_usize).map(|item| item.checked_sub(1)).collect();
    test.send(FolderEvent::Rows(Rows { places: Some(places), ..rows(items) }));
    assert_eq!(test.selected(), before);
    assert_eq!(test.view.read_with(test.cx, |view, _| view.scrolled()), 404. + 40.);

    // The selected item goes away, and nothing else takes its place.
    let mut items = (*test.view.read_with(test.cx, |view, _| view.rows.items.clone())).clone();
    let gone = items.iter().position(|item| item.name == before[0]).unwrap();
    let places = (0..items.len()).map(|item| (item != gone).then(|| item - usize::from(item > gone))).collect();
    items.remove(gone);
    test.send(FolderEvent::Rows(Rows { places: Some(places), ..rows(items) }));
    assert!(test.selected().is_empty());
}

#[gpui::test]
fn a_new_item_is_selected_when_it_appears(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    test.view.update(test.cx, |view, cx| view.select_name("New folder".into(), true, cx));
    test.cx.run_until_parked();
    assert!(test.selected().is_empty());
    test.send(FolderEvent::Rows(Rows { places: Some(vec![Some(0)]), ..named(&["a.txt", "New folder"]) }));
    assert_eq!(test.selected(), ["New folder"]);
    let renaming = test.view.read_with(test.cx, |view, cx| view.rename_facts(cx)).unwrap();
    assert_eq!(renaming.1, "New folder");
}

#[gpui::test]
fn new_items_are_selected_together_when_the_last_one_appears(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    test.view.update(test.cx, |view, cx| view.select_names(vec!["b.txt".into(), "c.txt".into()], cx));
    test.send(FolderEvent::Rows(Rows { places: Some(vec![Some(0)]), ..named(&["a.txt", "b.txt"]) }));
    assert!(test.selected().is_empty());
    test.send(FolderEvent::Rows(Rows { places: Some(vec![Some(0), Some(1)]), ..named(&["a.txt", "b.txt", "c.txt"]) }));
    assert_eq!(test.selected(), ["b.txt", "c.txt"]);
}

#[gpui::test]
fn coming_back_finds_the_scroll_and_the_selection(cx: &mut TestAppContext) {
    let names: Vec<String> = (10..99).map(|number| format!("{number}.txt")).collect();
    let folder = TestFolder::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let place = Place::Folder(folder.0.clone());
    let mut test = Test::at(place.clone(), cx);
    test.until("rows", |view| view.state == State::Ready);
    assert_eq!(test.shown(), names);
    let selection = SavedSelection { names: vec!["40.txt".into()], focused: Some("40.txt".into()) };
    for (scroll, expected) in [(500., 500.), (0., 0.)] {
        let visit = Visit { place: place.clone(), scroll, selection: selection.clone() };
        test.view.update_in(test.cx, |view, window, cx| view.open(&visit, window, cx));
        test.until("the selection", |view| view.selection.count() == 1 && view.state == State::Ready);
        let (scrolled, saved) = test.view.read_with(test.cx, |view, _| view.position());
        assert_eq!(saved, selection);
        // Without a scroll, as after going up, the selected item is brought into view.
        assert!(if expected == 0. { scrolled > 0. } else { scrolled == expected }, "{scrolled}");
    }
}

#[gpui::test]
fn a_folder_that_is_gone_offers_retry_and_the_folder_above(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["a.txt"]);
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.rows.visible.len() == 1);
    fs::remove_dir_all(&folder.0).unwrap();
    let above = folder.0.parent().map(ToOwned::to_owned);
    let gone = State::Failed { code: "not_found", above };
    test.until("the folder is gone", |view| view.state == gone);
    assert!(test.shown().is_empty());

    fs::create_dir(&folder.0).unwrap();
    fs::write(folder.0.join("b.txt"), "test").unwrap();
    test.act(ActionId::Refresh);
    test.until("rows again", |view| names(view) == ["b.txt"]);
}

#[gpui::test]
fn the_filter_narrows_and_escape_ends_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["cat.jpg", "cat.txt", "dog.jpg"]);
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.state == State::Ready);
    test.act(ActionId::FilterFolder);
    test.cx.simulate_input("cat");
    test.until("fewer rows", |view| names(view) == ["cat.jpg", "cat.txt"]);
    test.act(ActionId::SelectAll);
    let facts = test.view.read_with(test.cx, |view, _| view.facts());
    assert_eq!((facts.selected, facts.filtered_out), (2, 1));
    test.cx.simulate_keystrokes("escape");
    test.until("all rows", |view| view.rows.visible.len() == 3);
    assert!(test.view.read_with(test.cx, |view, _| view.filter.is_none()));
    // The keyboard is back in the list.
    test.cx.simulate_keystrokes("home");
    assert_eq!(test.selected(), ["cat.jpg"]);
}

#[gpui::test]
fn down_leaves_the_filter_for_the_rows_and_a_second_escape_ends_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["cat.jpg", "cat.txt", "dog.jpg"]);
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.state == State::Ready);
    test.act(ActionId::FilterFolder);
    test.cx.simulate_input("cat");
    test.until("fewer rows", |view| names(view) == ["cat.jpg", "cat.txt"]);
    test.cx.simulate_keystrokes("down home");
    assert_eq!(test.selected(), ["cat.jpg"]);
    test.act(ActionId::ClearSelection);
    assert!(test.selected().is_empty() && test.view.read_with(test.cx, |view, _| view.filter.is_some()));
    test.act(ActionId::ClearSelection);
    test.until("all rows", |view| view.filter.is_none() && view.rows.visible.len() == 3);
}

#[gpui::test]
fn the_selection_survives_sorting_filtering_and_a_refresh(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["cat.jpg", "cat.txt", "dog.jpg"]);
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.state == State::Ready);
    test.act(ActionId::SelectAll);
    test.act(ActionId::FilterFolder);
    test.cx.simulate_input("dog");
    test.until("one row", |view| names(view) == ["dog.jpg"]);
    // What the filter hides is safe from every action.
    assert_eq!(test.selected(), ["dog.jpg"]);
    test.act(ActionId::Refresh);
    test.cx.simulate_keystrokes("escape");
    test.until("all rows", |view| view.rows.visible.len() == 3);
    assert_eq!(test.selected().len(), 3);
    test.act(ActionId::SortByType);
    test.until("another order", |view| view.look.order.by == backend_core::items::SortBy::Type);
    assert_eq!(test.selected().len(), 3);
}

#[gpui::test]
fn icons_zoom_smoothly_and_keep_the_first_item_in_view(cx: &mut TestAppContext) {
    let mut test = Test::with(many(1000), cx);
    test.act(ActionId::ViewIcons);
    let first = |view: &FolderView| (view.scrolled() / view.row_step()) as usize * view.in_a_row();
    test.view.update(test.cx, |view, cx| {
        view.scroll_to(view.row_step() * 20.);
        cx.notify();
    });
    let (before, across) = test.view.read_with(test.cx, |view, _| (first(view), view.in_a_row()));
    let wheel = |up: f32| ScrollEvent {
        position: point(px(300.), px(300.)),
        delta: ScrollDelta::Lines(point(0., up)),
        modifiers: Modifiers::control(),
        ..ScrollEvent::default()
    };
    test.cx.simulate_event(wheel(3.));
    let (after, size) = test.view.read_with(test.cx, |view, _| (first(view), view.icons().unwrap()));
    assert!(before.abs_diff(after) < across && size > 96. && size < 120., "{before} {after} {size}");
    test.cx.simulate_event(wheel(300.));
    assert_eq!(test.view.read_with(test.cx, |view, _| view.icons()), Some(256.));
    test.cx.simulate_event(wheel(-300.));
    assert_eq!(test.view.read_with(test.cx, |view, _| view.icons()), Some(48.));
    // Two fingers that end twice as far apart make them twice as large.
    let pinch = |delta: f32| PinchEvent {
        position: point(px(300.), px(300.)),
        delta,
        modifiers: Modifiers::none(),
        phase: TouchPhase::Moved,
    };
    test.cx.simulate_event(pinch(0.5));
    test.cx.simulate_event(pinch(1. / 3.));
    let size = test.view.read_with(test.cx, |view, _| view.icons()).unwrap();
    assert!((size - 96.).abs() < 0.01, "{size}");
}

#[gpui::test]
fn the_list_follows_two_fingers_exactly(cx: &mut TestAppContext) {
    let test = Test::with(many(1000), cx);
    for moved in [-3., -40.5, -0.5, 10.] {
        let before = test.view.read_with(test.cx, |view, _| view.scrolled());
        test.cx.simulate_event(ScrollEvent {
            position: point(px(300.), px(300.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(moved))),
            ..ScrollEvent::default()
        });
        let after = test.view.read_with(test.cx, |view, _| view.scrolled());
        assert!((before - after - moved).abs() < 0.01, "{before} {after} {moved}");
    }
}

#[gpui::test]
fn only_pictures_near_the_screen_are_asked_for(cx: &mut TestAppContext) {
    let mut photos: Vec<Item> = (0..1000).map(|number| item(&format!("{number:04}.jpg"))).collect();
    photos[1].cloud_only = true;
    let mut test = Test::with(rows(photos), cx);
    test.act(ActionId::ViewIcons);
    let has = |view: &FolderView, name: &str| view.loaded_pictures().contains(&name);
    for (scroll, near, far) in [(0., "0000.jpg", "0900.jpg"), (100_000., "0999.jpg", "0000.jpg")] {
        test.view.update(test.cx, |view, cx| {
            view.scroll_to(scroll);
            cx.notify();
        });
        test.cx.run_until_parked();
        test.cx.executor().advance_clock(Duration::from_millis(100));
        test.until("pictures", |view| has(view, near));
        test.view.read_with(test.cx, |view, _| {
            assert!(!has(view, far) && !has(view, "0001.jpg"));
            assert!(view.loaded_pictures().len() < 100);
        });
    }
}

/// The time counts only for a release build: `cargo test --release -p frontend --lib frame -- --nocapture`
#[gpui::test]
fn a_frame_of_100_000_items_is_quick(cx: &mut TestAppContext) {
    let mut test = Test::with(many(100_000), cx);
    test.act(ActionId::SelectAll);
    for icons in [ActionId::ViewDetails, ActionId::ViewIcons] {
        test.act(icons);
        let mut slowest = Duration::ZERO;
        for step in 0..60_u16 {
            test.view.update(test.cx, |view, cx| {
                view.scroll_to(f32::from(step) * 1000.);
                cx.notify();
            });
            let started = Instant::now();
            test.cx.update(|window, cx| window.draw(cx).clear(cx));
            slowest = slowest.max(started.elapsed());
        }
        println!("slowest frame: {slowest:?}");
        assert!(cfg!(debug_assertions) || slowest < Duration::from_millis(16));
    }
}

#[gpui::test]
fn a_name_that_pretends_is_shown_as_it_is(cx: &mut TestAppContext) {
    let test = Test::with(named(&["photo.jpg.exe", "photo_\u{202e}gpj.exe", "photo.jpg"]), cx);
    test.view.update(test.cx, |view, _| {
        view.chosen.endings = false;
        let shown: Vec<_> = (0..3).map(|at| view.name_and_warning(at)).collect();
        assert_eq!(shown[0].0, "photo.jpg.exe");
        assert_eq!(shown[1].0, "photo_gpj.exe");
        assert_eq!(shown[2].0, "photo");
        assert!(shown[0].1 && shown[1].1 && !shown[2].1);
    });
}
