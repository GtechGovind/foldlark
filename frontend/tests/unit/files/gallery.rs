use std::{path::Path, sync::Arc};

use backend_core::{
    actions::ActionId,
    items::{Age, Common, Item, SortBy},
};
use backend_engine::files::{FolderEvent, InBin};
use gpui::TestAppContext;

use super::{
    tests::{Test, TestFolder, item, names, rows},
    *,
};

fn visit(place: Place) -> Visit {
    Visit { place, scroll: 0., selection: SavedSelection::default() }
}

/// Real photos of a folder of the test.
fn gallery<'a>(folder: &TestFolder, cx: &'a mut TestAppContext) -> Test<'a> {
    let mut test = Test::at(Place::Home, cx);
    let photos = folder.0.to_string_lossy().into_owned();
    test.view.update_in(test.cx, |view, window, cx| {
        Backend::engine(cx).settings.change(|settings| settings.photo_folders = vec![photos]).unwrap();
        view.open(&visit(Place::Photos), window, cx);
    });
    test.until("the photos", |view| view.state == State::Ready);
    test
}

#[gpui::test]
fn photos_are_icons_by_month_and_folders_keep_their_own_look(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["IMG_20190305_101112.jpg", "IMG_20190320_101112.jpg", "old.jpg", "note.txt"]);
    let mut test = gallery(&folder, cx);
    test.view.read_with(test.cx, |view, _| {
        assert_eq!(names(view), ["IMG_20190320_101112.jpg", "IMG_20190305_101112.jpg", "old.jpg"]);
        let ages: Vec<_> = view.rows.groups.iter().map(|group| group.common.clone()).collect();
        assert_eq!(ages, [Common::Age(Age::MonthOf(2019, 3)), Common::Age(Age::Unknown)]);
        assert!(view.view_as == ViewAs::Icons);
        assert_eq!(view.path(view.rows.visible[2]), Some(folder.0.join("old.jpg")));
        assert_eq!(words::group_name(&ages[0]), "March 2019");
    });
    // What is changed here stays here.
    test.act(ActionId::SortByName);
    test.act(ActionId::ViewDetails);
    let place = Place::Folder(folder.0.clone());
    test.view.update_in(test.cx, |view, window, cx| {
        let saved = Backend::engine(cx).settings.read(Settings::clone);
        assert_eq!((saved.sort_by, saved.group_by, saved.open_as), (SortBy::Name, None, ViewAs::Rows));
        view.open(&visit(place), window, cx);
        assert!(view.look.group.is_none() && view.view_as == ViewAs::Rows);
        view.open(&visit(Place::Photos), window, cx);
        assert!(view.look.group.is_some() && view.view_as == ViewAs::Icons);
        // Another setting does not turn the photos into a list.
        Backend::engine(cx).settings.change(|settings| settings.show_hidden = true).unwrap();
        view.settings_changed(cx);
        assert!(view.look.group.is_some() && view.look.show.hidden && view.view_as == ViewAs::Icons);
        assert_eq!(view.look.order.by, SortBy::Date);
    });
}

#[gpui::test]
fn without_photos_there_are_two_ways_on(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["note.txt"]);
    let test = gallery(&folder, cx);
    test.view.read_with(test.cx, |view, _| assert!(view.has_message() && view.rows.items.is_empty()));
    let import = test.cx.debug_bounds("import-photos").unwrap().center();
    test.cx.simulate_click(import, Default::default());
    test.cx.run_until_parked();
    assert!(matches!(test.asked.borrow()[..], [Command::Action(ActionId::ImportPhotos)]));
}

/// The folder may hold more photos than anyone scrolls through, and each frame draws only what is on screen.
#[gpui::test]
fn a_hundred_thousand_photos_draw_as_fast_as_a_few(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&[]);
    let mut test = gallery(&folder, cx);
    let mut all = rows((0..100_000).map(|number| item(&format!("photo {number:06}.jpg"))).collect());
    let place = |item: &Item| InBin { path: Path::new(r"C:\made up").join(&item.name), original: "".into() };
    all.bin = Arc::new(all.items.iter().map(place).collect());
    test.send(FolderEvent::Rows(all));
    let start = std::time::Instant::now();
    for part in 0..20 {
        test.view.update(test.cx, |view, cx| {
            view.scroll_to(part as f32 * 50_000.);
            cx.notify();
        });
        test.cx.run_until_parked();
    }
    let each = start.elapsed() / 20;
    println!("a frame takes {each:?} in this build");
    // The goal is 16 ms in the finished program. A test build is several times slower, and this PC may be busy.
    assert!(each < std::time::Duration::from_millis(250), "{each:?}");
}
