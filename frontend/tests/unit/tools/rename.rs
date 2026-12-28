//! The page that renames many items, in a window with real files.

use std::fs;

use backend_core::{
    navigation::Place,
    operations::rename_rules::{Put, RenameStep},
};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

use super::BatchRename;
use crate::{
    app::Backend,
    window::{
        MainWindow,
        tests::{Folder, go, messages, spoken, start, until},
    },
};

const NAMES: [&str; 3] = ["img 1.txt", "img 2.txt", "img 3.txt"];

/// A window with the page open for three files.
fn open(cx: &mut TestAppContext) -> (Folder, Entity<MainWindow>, Entity<BatchRename>, &mut VisualTestContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    NAMES.iter().for_each(|name| fs::write(inside.join(name), name).unwrap());
    go(&view, &inside, cx);
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a f2");
        view.read_with(cx, |view, _| view.batch_rename().is_some())
    });
    let page = view.read_with(cx, |view, _| view.batch_rename().unwrap());
    (folder, view, page, cx)
}

fn names(folder: &Folder) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder.0.join("in"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The new names, once they are known.
fn shown(page: &Entity<BatchRename>, cx: &mut VisualTestContext) -> Vec<String> {
    shown_or_left_alone(page, cx);
    page.read_with(cx, |page, _| page.names.lines.iter().map(|line| line.name.clone().unwrap()).collect())
}

#[gpui::test]
fn names_change_while_typing_and_one_undo_brings_them_back(cx: &mut TestAppContext) {
    let (folder, view, page, cx) = open(cx);
    // The keyboard is in the first box already.
    cx.simulate_input("img");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("trip");
    assert_eq!(shown(&page, cx), ["trip 1.txt", "trip 2.txt", "trip 3.txt"]);
    assert_eq!(names(&folder), NAMES);
    cx.update(|window, cx| page.update(cx, |page, cx| page.start(window, cx)));
    until(cx, |_| names(&folder) == ["trip 1.txt", "trip 2.txt", "trip 3.txt"]);
    // The page goes, and the keyboard is back in the files.
    until(cx, |cx| view.read_with(cx, |view, _| view.batch_rename().is_none()));
    until(cx, |cx| view.update(cx, |view, cx| view.can_undo(cx)));
    cx.simulate_keystrokes("ctrl-z");
    until(cx, |_| names(&folder) == NAMES);
}

#[gpui::test]
fn clashes_block_the_button_and_later_changes_are_noticed(cx: &mut TestAppContext) {
    let (folder, view, page, cx) = open(cx);
    let number = |start| RenameStep::Number { start, step: 1, digits: 1, place: Put::Whole };
    cx.update(|window, cx| page.update(cx, |page, cx| page.add(number(7), window, cx)));
    assert_eq!(shown(&page, cx), ["7.txt", "8.txt", "9.txt"]);
    assert!(page.read_with(cx, |page, _| page.can_start()));

    // Another program is faster.
    fs::write(folder.0.join(r"in\8.TXT"), "new").unwrap();
    cx.update(|window, cx| page.update(cx, |page, cx| page.start(window, cx)));
    until(cx, |cx| page.read_with(cx, |page, _| page.names.problems == 1));
    assert!(!page.read_with(cx, |page, _| page.can_start()));
    assert!(view.read_with(cx, |view, _| view.batch_rename().is_some()));
    assert_eq!(names(&folder), ["8.TXT", "img 1.txt", "img 2.txt", "img 3.txt"]);
    // The button beside the title goes to the bad name.
    page.update(cx, |page, cx| page.next_problem(cx));
    assert_eq!(page.read_with(cx, |page, _| page.row), 1);
}

#[gpui::test]
fn a_name_that_pretends_to_be_a_picture_is_marked(cx: &mut TestAppContext) {
    let (_folder, _view, page, cx) = open(cx);
    let (find, with) = (".txt".into(), ".jpg.exe".into());
    let step = RenameStep::Replace { find, with, regex: false, match_case: false };
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.with_ending = true;
            page.add(step, window, cx);
        });
    });
    assert_eq!(shown(&page, cx)[0], "img 1.jpg.exe");
    // It is allowed all the same.
    assert!(page.read_with(cx, |page, _| page.can_start()));
    let heard = format!("{:?}", spoken(cx));
    assert!(heard.contains("This is a program"), "{heard}");
}

#[gpui::test]
fn steps_are_saved_used_again_and_deleted(cx: &mut TestAppContext) {
    let (_folder, view, page, cx) = open(cx);
    cx.simulate_input("img");
    let menu = |page: &Entity<BatchRename>, cx: &mut VisualTestContext, label: &str| {
        let menu = page.update(cx, |page, cx| page.presets_menu(cx));
        let mut rows = menu.groups.into_iter().flatten().flat_map(|row| {
            let below = row.sub.clone().into_iter().flat_map(|menu| menu.groups).flatten().map(|row| ("delete", row));
            [("", row)].into_iter().chain(below).collect::<Vec<_>>()
        });
        let row = rows.find(|(what, row)| {
            let name = row.name.as_ref().map_or(row.label, |name| name.as_str());
            format!("{what}{name}") == label
        });
        let crate::menus::Choice::Do(work) = row.unwrap().1.choice else { panic!("no work") };
        cx.update(|window, cx| work(window, cx));
        cx.run_until_parked();
    };
    menu(&page, cx, "tools.rename.presets.save");
    cx.simulate_input("Trip");
    cx.simulate_keystrokes("enter");
    let saved = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.rename_presets.clone()))
    };
    assert_eq!(saved(cx).len(), 1);

    cx.simulate_keystrokes("escape escape");
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.batch_rename().is_none()));
    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    let page = view.read_with(cx, |view, _| view.batch_rename().unwrap());
    menu(&page, cx, "Trip");
    assert_eq!(shown(&page, cx), [" 1.txt", " 2.txt", " 3.txt"]);
    menu(&page, cx, "deleteTrip");
    assert!(saved(cx).is_empty());
}

#[gpui::test]
fn the_steps_stay_until_the_items_have_their_new_names(cx: &mut TestAppContext) {
    let (folder, view, page, cx) = open(cx);
    let is_open = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        view.read_with(cx, |view, _| view.batch_rename().is_some())
    };
    cx.simulate_input("img");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("trip");
    // The first Escape leaves the box, the second the page.
    cx.simulate_keystrokes("escape");
    assert!(is_open(cx));
    cx.simulate_keystrokes("escape");
    assert!(!is_open(cx));
    cx.simulate_keystrokes("f2");
    assert!(is_open(cx));
    assert_eq!(shown(&page, cx), ["trip 1.txt", "trip 2.txt", "trip 3.txt"]);
    // Another folder in between changes nothing.
    cx.simulate_keystrokes("escape alt-left");
    assert!(!is_open(cx));
    cx.simulate_keystrokes("alt-right");
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a f2");
        view.read_with(cx, |view, _| view.batch_rename().is_some())
    });
    assert_eq!(view.read_with(cx, |view, _| view.batch_rename()), Some(page.clone()));
    shown(&page, cx);
    cx.update(|window, cx| page.update(cx, |page, cx| page.start(window, cx)));
    until(cx, |_| names(&folder) == ["trip 1.txt", "trip 2.txt", "trip 3.txt"]);
    // Renamed is renamed: the same items begin anew.
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a f2");
        view.read_with(cx, |view, _| view.batch_rename().is_some_and(|new| new != page))
    });
}

#[gpui::test]
fn a_clash_is_told_below_both_names(cx: &mut TestAppContext) {
    let (_folder, _view, page, cx) = open(cx);
    cx.simulate_resize(size(px(900.), px(600.)));
    let wide = |cx: &mut VisualTestContext| cx.debug_bounds("rename-names-0").unwrap();
    shown(&page, cx);
    let usual = wide(cx);
    let step = RenameStep::Replace { find: "[0-9]".into(), with: "x".into(), regex: true, match_case: false };
    cx.update(|window, cx| page.update(cx, |page, cx| page.add(step, window, cx)));
    shown_or_left_alone(&page, cx);
    cx.run_until_parked();
    assert!(page.read_with(cx, |page, _| page.names.problems > 0));
    assert_eq!(wide(cx).size.width, usual.size.width);
}

#[gpui::test]
fn files_under_the_page_are_safe_and_it_goes_with_its_folder(cx: &mut TestAppContext) {
    let (folder, view, page, cx) = open(cx);
    cx.update(|window, cx| page.read(cx).focus.clone().focus(window, cx));
    cx.simulate_keystrokes("delete shift-delete ctrl-f");
    cx.run_until_parked();
    assert_eq!(names(&folder), NAMES);
    // The filter would open under the page.
    assert_eq!(messages(cx), 1);
    cx.simulate_keystrokes("ctrl-t");
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.batch_rename().is_none()));
    cx.simulate_keystrokes("ctrl-w");
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.batch_rename().is_some()));
    cx.simulate_keystrokes("alt-up");
    cx.run_until_parked();
    cx.simulate_keystrokes("alt-left");
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.batch_rename().is_none()));
}

#[gpui::test]
fn every_kind_of_step_fits_into_every_window(cx: &mut TestAppContext) {
    let (_folder, _view, page, cx) = open(cx);
    for (.., step) in super::rename_step::KINDS {
        cx.update(|window, cx| page.update(cx, |page, cx| page.add(step(), window, cx)));
    }
    shown_or_left_alone(&page, cx);
    for (width, height) in [(1400., 900.), (1000., 640.), (640., 480.)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.run_until_parked();
        let start = cx.debug_bounds("rename-start").unwrap();
        let list = cx.debug_bounds("rename-list").unwrap();
        assert!(start.right() <= px(width) && list.right() <= px(width), "{width}: {start:?} {list:?}");
        assert!(list.bottom() <= px(height) && list.size.height > px(80.) && list.size.width > px(300.), "{list:?}");
    }
}

/// Waits until the names are known, also when some items have none.
fn shown_or_left_alone(page: &Entity<BatchRename>, cx: &mut VisualTestContext) {
    until(cx, |cx| page.read_with(cx, |page, _| page.state == super::rename::State::Ready));
}

#[gpui::test]
fn names_are_edited_as_text_and_a_missing_line_blocks_the_button(cx: &mut TestAppContext) {
    let (folder, view, page, cx) = open(cx);
    shown(&page, cx);
    let write = |text: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let input = page.read(cx).text.as_ref().unwrap().input.clone();
            input.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
            page.update(cx, |page, cx| page.look_again(cx));
        });
        shown_or_left_alone(&page, cx);
    };
    cx.update(|window, cx| page.update(cx, |page, cx| page.edit_as_text(window, cx)));
    let text = |cx: &mut VisualTestContext| {
        page.read_with(cx, |page, cx| page.text.as_ref().map(|text| text.input.read(cx).value().to_string()))
    };
    assert_eq!(text(cx), Some(NAMES.join("\n")));
    write("a.txt\nb.txt", cx);
    assert!(!page.read_with(cx, |page, _| page.can_start()));
    assert_eq!(page.read_with(cx, |page, _| page.names.other_count), Some(2));
    // Escape leaves only the box, and all that was written stays.
    cx.simulate_keystrokes("escape");
    assert_eq!(text(cx).as_deref(), Some("a.txt\nb.txt"));
    assert!(view.read_with(cx, |view, _| view.batch_rename().is_some()));
    write("a.txt\nimg 2.txt\nimg 1.txt", cx);
    assert!(page.read_with(cx, |page, _| page.can_start()));
    cx.update(|window, cx| page.update(cx, |page, cx| page.start(window, cx)));
    until(cx, |_| names(&folder) == ["a.txt", "img 1.txt", "img 2.txt"]);
    assert_eq!(fs::read_to_string(folder.0.join(r"in\img 1.txt")).unwrap(), "img 3.txt");
}
