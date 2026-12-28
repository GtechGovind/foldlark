use gpui::TestAppContext;

use super::super::test_place::{Folder, Test};

fn open(test: &mut Test, item: &std::path::Path, to: &std::path::Path) {
    let (items, to) = (vec![item.to_path_buf()], to.to_path_buf());
    test.view.update_in(test.cx, |view, window, cx| view.choose_link(items, to, window, cx));
    let started = std::time::Instant::now();
    while !test.shows("transfers-link-hard") {
        assert!(started.elapsed() < std::time::Duration::from_secs(60), "the kinds never came");
        std::thread::sleep(std::time::Duration::from_millis(5));
        test.cx.run_until_parked();
        test.draw();
    }
}

#[gpui::test]
fn each_kind_says_what_it_means_or_why_not(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (file, to) = (place.file("a.txt", "a"), place.folder("to"));
    let mut test = Test::new(&place, cx);
    open(&mut test, &file, &to);
    let heard = test.heard();
    for words in ["Link to a.txt", "Shortcut. A small file", "Junction. Only for folders.", "Hard link. A second name"]
    {
        assert!(heard.contains(words), "{words}: {heard}");
    }
    // One that cannot be made stays as it is.
    test.click("transfers-link-junction");
    assert!(test.shows("transfers-links"));
    test.click("transfers-link-hard");
    assert!(!test.shows("transfers-links"));
    test.ended();
    assert_eq!(place.read("to/a.txt"), "a");
    std::fs::write(&file, "changed").unwrap();
    assert_eq!(place.read("to/a.txt"), "changed");
}

#[gpui::test]
fn a_folder_can_be_a_junction_by_keyboard(cx: &mut TestAppContext) {
    let place = Folder::new();
    let (folder, to) = (place.file("from/a.txt", "a").parent().unwrap().to_path_buf(), place.folder("to"));
    let mut test = Test::new(&place, cx);
    open(&mut test, &folder, &to);
    // From the shortcut over the symbolic link to the junction.
    (0..2).for_each(|_| test.press("tab"));
    test.press("enter");
    test.ended();
    assert_eq!(place.read("to/from/a.txt"), "a");
}
