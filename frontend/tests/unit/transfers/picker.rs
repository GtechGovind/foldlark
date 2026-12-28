use gpui::TestAppContext;

use super::{
    test_place::{Folder, Test},
    *,
};

fn open(test: &mut Test, items: &[&std::path::Path], moving: bool) {
    let items = items.iter().map(|item| item.to_path_buf()).collect();
    test.view.update_in(test.cx, |view, window, cx| view.pick(items, moving, window, cx));
    test.draw();
}

/// Draws again and again, because the folders come from other threads.
fn until_heard(test: &mut Test, text: &str) -> String {
    let started = std::time::Instant::now();
    loop {
        test.cx.run_until_parked();
        let heard = test.heard();
        if heard.contains(text) {
            return heard;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{text} never came: {heard}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui::test]
fn a_folder_that_was_used_is_offered_first(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (file, to) = (place.file("from/a.txt", "a"), place.folder("Holiday"));
    let mut test = Test::new(&place, cx);
    // A path leads to every folder.
    open(&mut test, &[&file], false);
    assert!(test.heard().contains("Copy a.txt to"));
    test.cx.simulate_input(to.to_str().unwrap());
    until_heard(&mut test, "Holiday, ");
    test.press("enter");
    assert!(!test.shows("transfers-picker"));
    test.ended();
    assert_eq!(place.read("Holiday/a.txt"), "a");

    let started = std::time::Instant::now();
    while !test.shows("transfers-pick-0") {
        // The use is saved on another thread.
        assert!(started.elapsed() < Duration::from_secs(60), "the folder is not remembered");
        if test.shows("transfers-picker") {
            test.press("escape");
        }
        open(&mut test, &[&file], true);
        std::thread::sleep(Duration::from_millis(50));
        test.cx.run_until_parked();
    }
    until_heard(&mut test, "Holiday, ");
    assert!(test.heard().contains("Move a.txt to"));
    test.press("escape");
    assert!(!test.shows("transfers-picker"));
}

#[gpui::test]
fn folders_nearby_are_offered_and_a_path_is_completed(cx: &mut TestAppContext) {
    let place = Folder::new();
    let file = place.file("from/a.txt", "a");
    let (inside, beside) = (place.folder("from/Zq reports"), place.folder("Zq reports old"));
    let mut test = Test::new(&place, cx);
    open(&mut test, &[&file], true);
    // The open folder comes before the one above it.
    test.cx.simulate_input("reports");
    let heard = until_heard(&mut test, "Zq reports old, ");
    assert!(heard.find("Zq reports, ").unwrap() < heard.find("Zq reports old, ").unwrap());
    test.press("escape");

    open(&mut test, &[&file], true);
    let half = beside.to_str().unwrap().strip_suffix("orts old").unwrap();
    test.cx.simulate_input(half);
    until_heard(&mut test, "Zq reports old, ");
    test.press("enter");
    test.ended();
    assert_eq!(place.read("Zq reports old/a.txt"), "a");
    assert!(inside.exists());
}

#[gpui::test]
fn folders_that_cannot_take_the_items_are_not_offered(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (moved, beside) = (place.folder("Zq from/Zq moved"), place.folder("Zq from/Zq beside"));
    let below = place.folder("Zq from/Zq moved/Zq below");
    let mut test = Test::new(&place, cx);
    for (moving, of_parent) in [(true, false), (false, true)] {
        open(&mut test, &[&moved], moving);
        test.cx.simulate_input("zq");
        let heard = until_heard(&mut test, "Zq beside, ");
        assert!(!heard.contains("Zq moved, "), "{heard}");
        assert_eq!(heard.contains("Zq from, "), of_parent, "a copy may stay where the item is");
        test.press("escape");
    }
    // Also not by its path.
    open(&mut test, &[&moved], true);
    test.cx.simulate_input(below.to_str().unwrap());
    until_heard(&mut test, "No folder found");
    assert!(beside.exists());
}

#[gpui::test]
fn a_path_that_is_no_folder_moves_nothing(cx: &mut TestAppContext) {
    let place = Folder::new();
    let file = place.file("a.txt", "a");
    let mut test = Test::new(&place, cx);
    open(&mut test, &[&file], true);
    test.cx.simulate_input(file.to_str().unwrap());
    until_heard(&mut test, "No folder found");
    test.press("enter");
    assert!(test.shows("transfers-picker") && test.view.read_with(test.cx, |view, _| view.works.is_empty()));
    assert_eq!(place.read("a.txt"), "a");
}
