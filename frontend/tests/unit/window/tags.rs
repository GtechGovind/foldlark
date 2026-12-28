//! Tags, collections and notes, from the dialog to the rows.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use backend_core::{
    actions::ActionId,
    navigation::Place,
    organise::{ListId, ListKind, Listed},
};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use gpui_component::WindowExt;

use super::{
    MainWindow,
    tests::{go, messages, place, run, spoken, start, until},
};
use crate::{
    app::{Command, FileWork, Organising},
    tools,
};

fn ask(view: &Entity<MainWindow>, what: Organising, cx: &mut VisualTestContext) {
    run(view, Command::Organise(what), cx);
}

pub fn hears(name: &str, cx: &mut VisualTestContext) -> bool {
    spoken(cx).iter().any(|node| node.to_string().contains(&format!("\"{name}")))
}

fn has_dialog(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

/// Waits for file work. On a busy PC Windows can take half a minute for one file.
pub fn until_done(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let start = std::time::Instant::now();
    while !done(cx) {
        assert!(start.elapsed().as_secs() < 100, "the work never ended");
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
}

pub fn click(name: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let at = cx.debug_bounds(name).expect(name).center();
    cx.simulate_click(at, Modifiers::default());
}

/// Makes a list through its dialog.
fn make(view: &Entity<MainWindow>, kind: ListKind, name: &str, items: &[&Path], cx: &mut VisualTestContext) -> ListId {
    ask(view, Organising::New { kind, items: items.iter().map(PathBuf::from).collect() }, cx);
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter");
    until(cx, |cx| !has_dialog(cx));
    let list = |cx: &gpui::App| tools::now(cx).lists.iter().find(|list| list.name == name).map(|list| list.id);
    until(cx, |cx| cx.read(list).is_some());
    cx.read(list).unwrap()
}

pub fn names(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown)
}

#[gpui::test]
fn a_tag_shows_beside_the_name_in_the_sidebar_and_in_search_and_follows_a_rename(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    let (a, b) = (inside.join("a.txt"), inside.join("b.txt"));
    std::fs::write(&a, "a").unwrap();
    std::fs::write(&b, "b").unwrap();
    go(&view, &inside, cx);
    let urgent = make(&view, ListKind::Tag, "Urgent", &[&a, &b], cx);
    until(cx, |cx| hears("a.txt, Urgent", cx));
    assert!(hears("Urgent, 2 items", cx));

    run(&view, Command::Work(FileWork::Rename { item: a, name: "c.txt".into() }), cx);
    until(cx, |cx| hears("c.txt, Urgent", cx));

    // Ctrl K finds it, and it opens like a folder.
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input("urgent");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    until(cx, |cx| place(&view, cx) == Place::List(Listed::Saved(urgent)));
    until(cx, |cx| names(&view, cx) == 2);
    assert_eq!(view.read_with(cx, |view, cx| view.place_name(&Place::List(Listed::Saved(urgent)), cx)), "Urgent");
    let out = Organising::Mark { items: [b].into(), list: urgent, on: false };
    ask(&view, out, cx);
    until(cx, |cx| names(&view, cx) == 1);

    // It asks, because it still has an item. The file stays.
    ask(&view, Organising::Remove(urgent), cx);
    click("tools-keep", cx);
    assert!(!has_dialog(cx));
    ask(&view, Organising::Remove(urgent), cx);
    click("tools-remove", cx);
    until(cx, |cx| cx.read(|cx| tools::now(cx).lists.is_empty()));
    until(cx, |cx| hears("This list was removed", cx));
    assert!(inside.join("c.txt").exists() && messages(cx) == 0);
}

#[gpui::test]
fn a_used_name_is_said_at_once_and_escape_leaves_everything(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    make(&view, ListKind::Collection, "Trip", &[], cx);
    ask(&view, Organising::New { kind: ListKind::Collection, items: Arc::default() }, cx);
    cx.simulate_input("trip");
    assert!(hears("This name is already used.", cx));
    cx.simulate_keystrokes("enter");
    assert!(has_dialog(cx));
    cx.simulate_keystrokes("escape");
    assert!(!has_dialog(cx));
    // Another look for a tag.
    ask(&view, Organising::New { kind: ListKind::Tag, items: Arc::default() }, cx);
    click("tools.color-2", cx);
    click("tools.shape-4", cx);
    click("tools-save", cx);
    // Nothing was typed.
    assert!(has_dialog(cx) && hears("Type a name.", cx));
}

#[gpui::test]
fn a_note_is_kept_and_can_be_removed(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    let file = inside.join("a.txt");
    std::fs::write(&file, "a").unwrap();
    go(&view, &inside, cx);
    ask(&view, Organising::Note(file.clone()), cx);
    cx.simulate_input("call back");
    cx.simulate_keystrokes("ctrl-enter");
    until(cx, |cx| hears("a.txt, has a note", cx));
    assert!(!has_dialog(cx));
    assert_eq!(&*cx.read(|cx| tools::now(cx).of(&file).unwrap().note.clone()), "call back");
    ask(&view, Organising::Note(file), cx);
    cx.simulate_keystrokes("ctrl-a backspace");
    click("tools-save", cx);
    until(cx, |cx| cx.read(|cx| tools::now(cx).marked.is_empty()));
}

#[gpui::test]
fn a_search_is_saved_from_the_box_and_opens_like_a_folder(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    std::fs::create_dir(inside.join("deep")).unwrap();
    std::fs::write(inside.join(r"deep\report.txt"), "a").unwrap();
    std::fs::write(inside.join("other.txt"), "b").unwrap();
    go(&view, &inside, cx);
    cx.simulate_keystrokes("ctrl-k");
    // Without words there is nothing to save.
    assert!(cx.debug_bounds("search-save").is_none());
    cx.simulate_input("repo");
    until(cx, |cx| cx.debug_bounds("search-save").is_some());
    cx.simulate_keystrokes("ctrl-s");
    // The words are the name, until another one is typed.
    until(cx, has_dialog);
    cx.simulate_keystrokes("enter");
    until(cx, |cx| !has_dialog(cx));
    let saved = |cx: &gpui::App| tools::now(cx).lists.iter().find(|list| list.name == "repo").cloned();
    until(cx, |cx| cx.read(saved).is_some());
    let list = cx.read(saved).unwrap();
    assert_eq!(list.kind, ListKind::Search);
    assert_eq!(list.search.unwrap().folder, Some(inside));
    run(&view, Command::Go(Place::List(Listed::Saved(list.id))), cx);
    until(cx, |cx| names(&view, cx) == 1);
    assert!(hears("report.txt", cx));
}

#[gpui::test]
fn the_items_of_a_tag_can_be_renamed_together_and_get_checksums(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let files = ["one", "two"].map(|name| folder.make(name).join("a.txt"));
    files.iter().for_each(|file| std::fs::write(file, "a").unwrap());
    let tag = make(&view, ListKind::Tag, "Urgent", &[&files[0], &files[1]], cx);
    go_to_list(&view, tag, cx);
    // A page needs both, and a second Escape leads back to the list.
    cx.simulate_keystrokes("ctrl-a f2");
    assert!(view.read_with(cx, |view, _| view.batch_rename().is_some()));
    cx.simulate_keystrokes("escape escape");
    run(&view, Command::Action(ActionId::Checksums), cx);
    assert!(view.read_with(cx, |view, _| view.checksums().is_some()));
    until(cx, |cx| hears(r"one\\a.txt", cx) && hears(r"two\\a.txt", cx));
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |view, _| view.cover().is_none()));

    let names = files.iter().map(|file| (file.clone(), "b.txt".to_owned())).collect();
    run(&view, Command::Work(FileWork::RenameMany(names)), cx);
    until_done(cx, |cx| hears("b.txt, Urgent", cx));
    assert!(files.iter().all(|file| file.with_file_name("b.txt").exists()));
    assert_eq!(place(&view, cx), Place::List(Listed::Saved(tag)));
}

fn go_to_list(view: &Entity<MainWindow>, list: ListId, cx: &mut VisualTestContext) {
    run(view, Command::Go(Place::List(Listed::Saved(list))), cx);
    until(cx, |cx| names(view, cx) == 2);
}
