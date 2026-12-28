//! What a search found, shown like a folder without saving it.

use std::fs;

use backend_core::{
    actions::ActionId,
    items::SortBy,
    navigation::Place,
    organise::{Listed, LookFor},
};
use gpui::TestAppContext;

use super::{
    tests::{place, run, start, until},
    tests_tags::{hears, names, until_done},
};
use crate::app::{Command, FileWork};

#[gpui::test]
fn only_the_chosen_files_are_moved_while_the_results_change(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (inside, to) = (folder.make("in"), folder.make("to"));
    fs::create_dir(inside.join("deep")).unwrap();
    for name in ["b report.txt", "c report.txt", r"deep\d report.txt", "other.txt"] {
        fs::write(inside.join(name), name).unwrap();
    }
    let search = LookFor { words: "report".into(), folder: Some(inside.clone()) };
    let found = Place::List(Listed::Found(search));
    run(&view, Command::Go(found.clone()), cx);
    until(cx, |cx| names(&view, cx) == 3);
    assert_eq!(view.read_with(cx, |view, cx| view.place_name(&found, cx)), "report");
    assert!(cx.read(|cx| crate::tools::now(cx).lists.is_empty()), "nothing was saved");

    // The first two rows are chosen with the keys.
    cx.simulate_keystrokes("home shift-down");
    let chosen = view.update(cx, |view, cx| view.selected(cx));
    assert_eq!(chosen, [inside.join("b report.txt"), inside.join("c report.txt")]);
    // Meanwhile another program adds one before them, takes one away, and gives one another name.
    fs::write(inside.join("a report.txt"), "new").unwrap();
    fs::rename(inside.join(r"deep\d report.txt"), inside.join("bb report.txt")).unwrap();
    run(&view, Command::Action(ActionId::Refresh), cx);
    until(cx, |cx| hears("a report.txt", cx) && hears("bb report.txt", cx));
    let still = view.update(cx, |view, cx| view.selected(cx));
    assert_eq!(still, chosen, "the choice stays with the files and not with the rows");

    run(&view, Command::Work(FileWork::Move { items: still, to: to.clone() }), cx);
    // More changes while they are being moved.
    fs::write(inside.join("aa report.txt"), "new").unwrap();
    until_done(cx, |cx| to.join("c report.txt").exists() && !hears("c report.txt", cx));
    let mut moved: Vec<_> = fs::read_dir(&to).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    moved.sort_unstable();
    assert_eq!(moved, ["b report.txt", "c report.txt"]);
    for name in ["a report.txt", "aa report.txt", "bb report.txt", "other.txt"] {
        assert!(inside.join(name).exists(), "{name}");
    }
    run(&view, Command::Action(ActionId::Refresh), cx);
    until(cx, |cx| names(&view, cx) == 3);
    assert_eq!(place(&view, cx), found);

    // It sorts, makes groups and shows a preview like every folder, and Back leaves it.
    run(&view, Command::Action(ActionId::SortByName), cx);
    cx.simulate_keystrokes("home");
    let first = view.update(cx, |view, cx| view.selected(cx));
    assert_eq!(first, [inside.join("bb report.txt")]);
    run(&view, Command::Action(ActionId::GroupByType), cx);
    assert_eq!(
        view.read_with(cx, |view, cx| view.active_pane().unwrap().shown_folder().unwrap().read(cx).view(cx).group),
        Some(SortBy::Type)
    );
    run(&view, Command::Action(ActionId::Preview), cx);
    until(cx, |cx| cx.debug_bounds("preview-close").is_some());
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("alt-left");
    assert_eq!(place(&view, cx), Place::Home);
}
