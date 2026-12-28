//! The page with the rules of a folder, in a window with real files.

use std::{
    fs,
    time::{Duration, Instant},
};

use backend_core::{
    actions::ActionId,
    navigation::Place,
    organise::rules::{FolderRules, SortRule},
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use gpui_component::input::InputState;

use super::{RulesPage, rules::Found};
use crate::{
    app::{Backend, Command, change_settings},
    window::tests::{go, run, start, until},
};

fn set(input: &Entity<InputState>, text: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx)));
}

fn is_found(page: &Entity<RulesPage>, count: usize, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| matches!(&page.read(cx).found, Found::Trial(trial) if trial.lines.len() == count))
}

#[gpui::test]
fn the_page_shows_what_would_happen_and_then_does_it(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    for name in ["a.pdf", "b.pdf", "c.txt"] {
        fs::write(inside.join(name), name).unwrap();
    }
    go(&view, &inside, cx);
    run(&view, Command::Action(ActionId::FolderRules), cx);
    let page = view.read_with(cx, |view, _| view.folder_rules().unwrap());
    let (names, to) = page.read_with(cx, |page, _| (page.cards[0].names.clone(), page.cards[0].to.clone()));
    // The keyboard is in the first box of an empty page.
    cx.simulate_input("*.pdf");
    assert_eq!(names.read_with(cx, |input, _| input.value().to_string()), "*.pdf");
    // A rule without a folder is not saved.
    assert!(!cx.update(|_, cx| page.read(cx).can_save(cx)));
    set(&to, "..", cx);
    assert!(!cx.update(|_, cx| page.read(cx).can_save(cx)));
    set(&to, "papers", cx);
    // What was found for the older rules cannot be started.
    assert!(!cx.update(|_, cx| page.read(cx).can_sort(cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    until(cx, |cx| is_found(&page, 2, cx));
    assert!(inside.join("a.pdf").exists() && !inside.join("papers").exists());

    cx.update(|window, cx| page.update(cx, |page, cx| page.sort(window, cx)));
    until(cx, |_| inside.join("papers/b.pdf").exists() && inside.join("papers/a.pdf").exists());
    assert!(inside.join("c.txt").exists());
    assert!(view.read_with(cx, |view, _| view.folder_rules().is_none()));
    let saved = cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.folder_rules.clone()));
    let rule = SortRule { names: "*.pdf".into(), to: "papers".into() };
    assert_eq!((saved.len(), &saved[0].folder, &saved[0].rules), (1, &inside, &vec![rule]));

    // Opened again it has the rule. Without any rule the folder is forgotten.
    run(&view, Command::Action(ActionId::FolderRules), cx);
    let page = view.read_with(cx, |view, _| view.folder_rules().unwrap());
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            assert_eq!(page.cards.len(), 1);
            page.remove(0, window, cx);
            page.save(window, cx);
        });
    });
    cx.run_until_parked();
    assert!(cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.folder_rules.is_empty())));
}

#[gpui::test]
fn new_files_are_sorted_once_the_rules_are_saved_and_it_can_be_undone(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    let rule = SortRule { names: "*.txt".into(), to: "sorted".into() };
    let set = FolderRules { folder: inside.clone(), as_they_arrive: true, rules: vec![rule] };
    cx.update(|_, cx| change_settings(move |settings| settings.folder_rules = vec![set], cx));
    // Files that are there before the folder is followed stay, so there is a new one every few seconds.
    let (mut number, mut written) = (0, Instant::now() - Duration::from_secs(10));
    until(cx, |cx| {
        if written.elapsed() > Duration::from_secs(6) {
            fs::write(inside.join(format!("{number}.txt")), "new").unwrap();
            (number, written) = (number + 1, Instant::now());
        }
        inside.join("sorted").exists() && view.update(cx, |view, cx| view.can_undo(cx))
    });
    // Without rules nobody follows it any more.
    cx.update(|_, cx| change_settings(|settings| settings.folder_rules.clear(), cx));
    cx.run_until_parked();
}
