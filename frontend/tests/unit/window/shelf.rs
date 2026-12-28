use std::fs;

use backend_core::{actions::ActionId, navigation::remote_path};
use gpui::{Entity, ExternalPaths, FileDropEvent, Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::*;
use crate::{
    app::Command,
    window::{
        spring::tests::{drag_ours, folder_and_below},
        tests::{Folder, go, messages, run, start, until},
    },
};

fn paths(cx: &mut VisualTestContext) -> Vec<String> {
    let name = |path: ItemPath| path.file_name().unwrap().to_string_lossy().into_owned();
    cx.update(|_, cx| kept(cx).map(Basket::paths).unwrap_or_default()).into_iter().map(name).collect()
}

/// Goes to a folder with these files and puts all of them on the shelf.
fn collect(folder: &Folder, name: &str, files: &[&str], view: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    let inside = folder.make(name);
    files.iter().for_each(|file| fs::write(inside.join(file), file).unwrap());
    go(view, &inside, cx);
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown == files.len()));
    run(view, Command::Action(ActionId::SelectAll), cx);
    run(view, Command::Action(ActionId::PutOnShelf), cx);
}

fn use_shelf(view: &Entity<MainWindow>, work: ShelfWork, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.use_shelf(work, window, cx)));
}

#[gpui::test]
fn files_from_many_folders_are_copied_and_moved_at_once(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    run(&view, Command::Action(ActionId::ShowShelf), cx);
    assert_eq!(messages(cx), 1, "an empty shelf says so");
    collect(&folder, "one", &["a.txt", "gone.txt"], &view, cx);
    collect(&folder, "two", &["b.txt"], &view, cx);
    assert_eq!(paths(cx), ["a.txt", "gone.txt", "b.txt"]);
    run(&view, Command::Action(ActionId::ShowShelf), cx);
    assert!(view.read_with(cx, |view, _| view.shelf.is_open));

    fs::remove_file(folder.0.join(r"one\gone.txt")).unwrap();
    let to = folder.make("to");
    go(&view, &to, cx);
    let before = messages(cx);
    use_shelf(&view, ShelfWork::Copy, cx);
    until(cx, |_| to.join("a.txt").exists() && to.join("b.txt").exists());
    // The missing one is marked and skipped with a note.
    assert!(messages(cx) > before);
    assert_eq!(cx.update(|_, cx| kept(cx).unwrap().gone()), 1);
    assert!(!to.join("gone.txt").exists());

    // What has moved is not on the shelf any more.
    let other = folder.make("other");
    go(&view, &other, cx);
    use_shelf(&view, ShelfWork::Move, cx);
    until(cx, |cx| paths(cx) == ["gone.txt"]);
    assert!(other.join("a.txt").exists() && !folder.0.join(r"one\a.txt").exists());
    cx.update(|window, cx| {
        let left = kept(cx).unwrap().paths();
        view.update(cx, |view, cx| view.take_off_shelf(&left, window, cx));
    });
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.shelf.is_open));
}

#[gpui::test]
fn dropped_files_stay_on_the_shelf_and_the_folder_below_does_not_get_them(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (from, inside) = (folder.make("from"), folder.make("in"));
    fs::write(from.join("a.txt"), "a").unwrap();
    go(&view, &inside, cx);
    assert!(cx.debug_bounds("shelf").is_none());
    let files = ExternalPaths([from.join("a.txt")].into_iter().collect());
    let front = cx.debug_bounds("front").unwrap().center();
    cx.simulate_event(FileDropEvent::Entered { position: front, paths: files });
    cx.simulate_event(FileDropEvent::Pending { position: front });
    cx.run_until_parked();
    let at = cx.debug_bounds("shelf").expect("no shelf to drop on").center();
    cx.simulate_event(FileDropEvent::Pending { position: at });
    cx.run_until_parked();
    cx.simulate_event(FileDropEvent::Submit { position: at });
    cx.simulate_event(FileDropEvent::Exited);
    cx.run_until_parked();
    assert_eq!(paths(cx), ["a.txt"]);
    assert!(from.join("a.txt").exists() && !inside.join("a.txt").exists());
    cx.simulate_keystrokes("ctrl-b");
    assert!(view.read_with(cx, |view, _| view.shelf.is_open));
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |view, _| view.shelf.is_open));
}

#[gpui::test]
fn what_windows_does_not_drag_is_kept_or_refused(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    folder.make(r"in\sub");
    fs::write(inside.join("a.txt"), "a").unwrap();
    go(&view, &inside, cx);
    let (row, file) = folder_and_below(&view, cx);
    drag_ours(MouseButton::Right, file, row, cx);
    let shelf = cx.debug_bounds("shelf").unwrap().center();
    cx.simulate_mouse_move(shelf, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_up(shelf, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(paths(cx), ["a.txt"]);

    // A server is not on this PC, however the files come here.
    let before = messages(cx);
    let far = remote_path("Server", "a.txt");
    cx.update(|window, cx| view.update(cx, |view, cx| view.put_on_shelf(vec![far], window, cx)));
    assert_eq!((paths(cx), messages(cx)), (vec!["a.txt".into()], before + 1));
}
