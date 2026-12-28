//! Folders open in the list, everything below in one list, tiles, signs and full dates.

use std::{
    fs,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use backend_core::{actions::ActionId, settings::ColumnId};
use backend_engine::files::Below;
use gpui::{TestAppContext, VisualTestContext};

use super::tests::{Test, TestFolder, many, named, names};
use super::*;

/// `dir` holds a folder and two files, and a file with the name of one outside.
fn made() -> TestFolder {
    let folder = TestFolder::new(&["same.txt", "z.txt"]);
    fs::create_dir_all(folder.0.join("dir/inner")).unwrap();
    for file in ["dir/b.txt", "dir/same.txt", "dir/inner/deep.txt"] {
        fs::write(folder.0.join(file), "inside").unwrap();
    }
    folder
}

fn open<'a>(folder: &TestFolder, cx: &'a mut TestAppContext) -> Test<'a> {
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("the folder is here", |view| view.state == State::Ready && !view.rows.items.is_empty());
    test
}

fn press(test: &mut Test, keys: &str) {
    let cx: &mut VisualTestContext = test.cx;
    cx.simulate_keystrokes(keys);
}

fn focused(test: &mut Test) -> String {
    test.view.read_with(test.cx, |view, _| {
        let row = view.selection.focused_row(&view.rows.visible).unwrap();
        view.path(view.rows.visible[row]).unwrap().file_name().unwrap().to_string_lossy().into_owned()
    })
}

#[gpui::test]
fn arrow_keys_open_folders_in_place_and_close_them(cx: &mut TestAppContext) {
    let folder = made();
    let mut test = open(&folder, cx);
    press(&mut test, "home right");
    test.until("the folder is open", |view| view.rows.visible.len() == 6);
    assert_eq!(
        test.view.read_with(test.cx, |view, _| names(view)),
        ["dir", "inner", "b.txt", "same.txt", "same.txt", "z.txt"]
    );
    assert_eq!(focused(&mut test), "dir");
    // Into it, and open the next one.
    press(&mut test, "right right");
    test.until("the inner folder is open", |view| view.rows.visible.len() == 7);
    press(&mut test, "right");
    assert_eq!(focused(&mut test), "deep.txt");
    let paths = test.view.read_with(test.cx, |view, _| view.selected());
    assert_eq!(&*paths[0], &*folder.0.join("dir").join("inner").join("deep.txt"));
    // On a file, right does nothing. Left goes to the folder around it.
    press(&mut test, "right left");
    assert_eq!(focused(&mut test), "inner");
    press(&mut test, "left left");
    assert_eq!(focused(&mut test), "dir");
    press(&mut test, "left");
    test.until("all is closed", |view| view.rows.visible.len() == 3);
    assert_eq!(focused(&mut test), "dir");
}

#[gpui::test]
fn the_same_name_in_two_folders_stays_two_files(cx: &mut TestAppContext) {
    let folder = made();
    let mut test = open(&folder, cx);
    press(&mut test, "home right");
    test.until("the folder is open", |view| view.rows.visible.len() == 6);
    test.view.update_in(test.cx, |view, window, cx| {
        let same: Vec<_> = (0..view.rows.items.len()).filter(|&at| view.rows.items[at].name == "same.txt").collect();
        let key = |item| draw::pictures::picture_key(&view.rows, item);
        assert_ne!(key(same[0]), key(same[1]));
        assert_ne!(view.path(same[0]), view.path(same[1]));
        // Going back selects by name, which would be wrong here.
        view.selection.all(&view.rows.visible);
        assert!(view.position().1.names.is_empty());
        view.select_name("same.txt".into(), false, cx);
        view.find_awaited(window, cx);
        let selected = view.selected();
        assert_eq!(&*selected[0], &*folder.0.join("same.txt"));
    });
    // Another view has no place for it. Another folder starts closed.
    test.act(ActionId::ViewIcons);
    test.until("all is closed", |view| view.rows.visible.len() == 3);
}

#[gpui::test]
fn everything_below_is_one_list_until_it_is_turned_off(cx: &mut TestAppContext) {
    let folder = made();
    let mut test = open(&folder, cx);
    test.act(ActionId::ViewFlat);
    test.until("all is here", |view| view.rows.visible.len() == 7 && view.state == State::Ready);
    assert!(test.view.read_with(test.cx, |view, cx| view.view(cx).is_flat));
    let folders = |view: &FolderView| view.rows.visible.iter().filter_map(|&item| view.folder_below(item)).count();
    assert_eq!(test.view.read_with(test.cx, |view, _| folders(view)), 4);
    // Nothing opens in place now, and refreshing keeps the view.
    press(&mut test, "home right");
    test.act(ActionId::Refresh);
    test.until("it is read again", |view| view.rows.visible.len() == 7 && view.state == State::Ready);
    test.act(ActionId::ViewTiles);
    test.act(ActionId::ViewFlat);
    test.until("only the folder", |view| view.rows.visible.len() == 3);
}

#[gpui::test]
fn stopping_keeps_what_is_here_and_the_folder_stays_watched(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&[]);
    for number in 0..300 {
        fs::create_dir(folder.0.join(number.to_string())).unwrap();
    }
    let mut test = open(&folder, cx);
    test.act(ActionId::ViewFlat);
    test.until("the walk has begun", |view| view.rows.below.is_flat);
    test.view.update_in(test.cx, |view, window, cx| view.stop(window, cx));
    test.until("it stopped", |view| view.state == State::Ready);
    fs::write(folder.0.join("new.txt"), "").unwrap();
    test.until("the new file", |view| view.rows.items.iter().any(|item| item.name == "new.txt"));
    assert!(test.view.read_with(test.cx, |view, _| !view.not_watched));
}

#[gpui::test]
fn tiles_lie_beside_each_other_and_show_facts(cx: &mut TestAppContext) {
    let mut test = Test::with(many(1000), cx);
    test.act(ActionId::ViewTiles);
    let across = test.view.read_with(test.cx, |view, _| view.in_a_row());
    assert_eq!(across, 2);
    press(&mut test, "home right down");
    let row = test.view.read_with(test.cx, |view, _| view.selection.focused_row(&view.rows.visible));
    assert_eq!(row, Some(1 + across));
    // The wheel makes only icons larger.
    test.act(ActionId::LargerIcons);
    assert_eq!(test.view.read_with(test.cx, |view, _| view.in_a_row()), across);
}

#[gpui::test]
fn signs_and_full_dates_are_there_when_they_are_wanted(cx: &mut TestAppContext) {
    let now = SystemTime::now();
    let mut new = named(&["folder", "large.mkv", "new.txt"]);
    let items = Arc::make_mut(&mut new.items);
    items[1].size = 3 << 30;
    items.iter_mut().for_each(|item| item.modified = Some(now));
    let mut test = Test::with(new, cx);
    let look = |view: &FolderView| {
        let item = &view.rows.items[1];
        (
            view.dates().text(item, now),
            [ColumnId::Date, ColumnId::Size, ColumnId::Type].map(|id| view.sign_width(&id) > 0.),
        )
    };
    let (short, signs) = test.view.read_with(test.cx, |view, _| look(view));
    assert_eq!((short.len(), signs), (5, [false; 3]));
    test.change(|settings| {
        (settings.full_dates, settings.mark_new, settings.mark_large, settings.mark_types) = (true, true, true, true);
    });
    let (full, signs) = test.view.read_with(test.cx, |view, _| look(view));
    assert_eq!(full, backend_engine::files::full_date(now).unwrap());
    assert_eq!(signs, [true; 3]);
    test.act(ActionId::ViewTiles);
}

/// The time counts only for a release build: `cargo test --release -p frontend --lib frame -- --nocapture`
#[gpui::test]
fn a_frame_of_everything_below_with_all_signs_is_quick(cx: &mut TestAppContext) {
    let mut new = many(100_000);
    let now = SystemTime::now();
    Arc::make_mut(&mut new.items).iter_mut().for_each(|item| (item.modified, item.size) = (Some(now), 3 << 30));
    new.below = Below {
        within: Arc::new((0..100_000).map(|item| item % 1000).collect()),
        folders: Arc::new((0..1000).map(|at| format!("projects/of the year/{at}").into()).collect()),
        is_flat: true,
        ..Below::default()
    };
    let mut test = Test::with(new, cx);
    test.change(|settings| {
        (settings.full_dates, settings.mark_new, settings.mark_large, settings.mark_types) = (true, true, true, true);
    });
    for view in [ActionId::ViewDetails, ActionId::ViewTiles] {
        test.act(view);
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
fn work_on_many_items_knows_which_folder_each_is_in(cx: &mut TestAppContext) {
    let folder = made();
    let mut test = open(&folder, cx);
    press(&mut test, "home right");
    test.until("the folder is open", |view| view.rows.visible.len() == 6);
    // Two files are called "same.txt", and the bar finds both.
    let same = [folder.0.join("dir").join("same.txt"), folder.0.join("same.txt")];
    test.view.update_in(test.cx, |view, window, cx| {
        // Picking adds to what is selected already.
        view.selection.clear();
        view.open_pick(window, cx);
        let input = view.pick.as_ref().unwrap().input.clone();
        input.update(cx, |input, cx| input.set_value("same", window, cx));
        view.pick_again(cx);
        view.pick(window, cx);
    });
    let (selected, renamed, listed) =
        test.view.read_with(test.cx, |view, _| (view.selected(), view.to_rename(), view.listed()));
    assert_eq!(selected, same);
    assert_eq!(renamed.into_iter().map(|item| item.path).collect::<Vec<_>>(), same);
    assert_eq!(listed.into_iter().map(|(path, _)| path).collect::<Vec<_>>(), same);
}
