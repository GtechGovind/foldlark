//! Archives in the whole window, with the real program that reads and writes them. Changing one is tested in
//! `plugins/archives`, because it uses the real Recycle Bin and has to clean up there.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Once,
    time::Duration,
};

use backend_core::{
    actions::{ActionId, own::OwnCommand},
    navigation::Place,
};
use backend_engine::{
    archives::{Format, How, Level, Password},
    operations::Fetched,
};
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use gpui_component::WindowExt;

use super::{
    MainWindow,
    spring::{
        HOLD,
        tests::{drag_ours, folder_and_below},
    },
    tests::{messages, place, run, spoken, start, until},
};
use crate::{
    app::{Command, FileWork},
    tools::CoverPage,
};

/// The app looks for its plugins beside itself. Building the whole workspace makes this one, but testing the
/// frontend alone does not. Then there is nothing to test here.
fn has_plugin() -> bool {
    static COPY: Once = Once::new();
    let own = std::env::current_exe().unwrap();
    let beside = own.with_file_name("foldlark-archives.exe");
    let built = own.ancestors().skip(2).map(|folder| folder.join("foldlark-archives.exe")).find(|file| file.exists());
    COPY.call_once(|| {
        if let Some(built) = built {
            fs::copy(built, &beside).unwrap();
        }
    });
    if !beside.exists() {
        println!("not tested, because foldlark-archives.exe is not built");
    }
    beside.exists()
}

fn pack(items: Vec<PathBuf>, to: &Path, password: Option<&str>) -> Command {
    let password = password.map(|password| Password(password.into()));
    let how = How { format: Format::Zip, level: Level::Fast, password, part_size: None };
    Command::Work(FileWork::Pack { items, to: to.into(), how })
}

fn selected(view: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    let name = |path: PathBuf| path.file_name().unwrap().to_string_lossy().into_owned();
    view.update(cx, |view, cx| view.selected(cx)).into_iter().map(name).collect()
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there")).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn has_dialog(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

#[gpui::test]
fn an_archive_is_made_opened_read_and_extracted(cx: &mut TestAppContext) {
    if !has_plugin() {
        return;
    }
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("work")));
    let work = folder.0.join("work");
    fs::create_dir(work.join("trip")).unwrap();
    fs::write(work.join(r"trip\one.txt"), "one").unwrap();
    fs::write(work.join(r"trip\two.txt"), "two").unwrap();
    let archive = work.join("trip.zip");

    // The new archive gets selected where the user is.
    run(&view, pack(vec![work.join("trip")], &archive, None), cx);
    until(cx, |cx| selected(&view, cx) == ["trip.zip"]);
    let situation = |cx: &mut VisualTestContext| view.update(cx, |view, cx| view.situation(false, cx));
    assert!(situation(cx).only_archives && !situation(cx).in_archive);

    // Space lists what is inside.
    run(&view, Command::Action(ActionId::Preview), cx);
    until(cx, |cx| cx.debug_bounds("preview-archive").is_some());
    let heard = format!("{:?}", spoken(cx));
    assert!(heard.contains("2 files, 1 folder, 6 bytes when extracted"), "{heard}");
    assert!(heard.contains("one.txt, 3 bytes"), "{heard}");
    cx.simulate_keystrokes("escape");

    // It opens like a folder, and up leads out of it.
    run(&view, Command::Action(ActionId::Open), cx);
    until(cx, |cx| situation(cx).in_archive);
    assert_eq!(place(&view, cx), Place::Folder(archive.clone()));
    assert!(!situation(cx).is_read_only);
    run(&view, Command::Open(vec![archive.join("trip")]), cx);
    until(cx, |cx| place(&view, cx) == Place::Folder(archive.join("trip")));
    until(cx, |cx| view.update(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown) == 2);

    // The preview has a button for these, but nothing outside the archive could find the file.
    // Both give the same message, which shows once.
    let before = messages(cx);
    for ask in [Command::ShowProperties, Command::Share] {
        run(&view, ask(vec![archive.join(r"trip\one.txt")]), cx);
        assert_eq!((messages(cx), has_dialog(cx)), (before + 1, false));
    }

    // Files that were taken out for a drag that is over by now.
    let items = vec![archive.join(r"trip\one.txt")];
    let before = messages(cx);
    run(&view, Command::Work(FileWork::Fetch { items, reason: Fetched::Drag }), cx);
    until(cx, |cx| messages(cx) > before);

    // With nothing selected it is about the whole archive, and the result lies beside it.
    fs::rename(work.join("trip"), work.join("old")).unwrap();
    run(&view, Command::Action(ActionId::ClearSelection), cx);
    run(&view, Command::Action(ActionId::ExtractSmart), cx);
    until(cx, |_| fs::read_to_string(work.join(r"trip\two.txt")).is_ok_and(|text| text == "two"));
}

#[gpui::test]
fn a_locked_archive_asks_until_the_password_fits(cx: &mut TestAppContext) {
    if !has_plugin() {
        return;
    }
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("work")));
    let work = folder.0.join("work");
    fs::write(work.join("one.txt"), "one").unwrap();
    let archive = work.join("locked.zip");
    run(&view, pack(vec![work.join("one.txt")], &archive, Some("right")), cx);
    until(cx, |cx| selected(&view, cx) == ["locked.zip"]);

    run(&view, Command::Action(ActionId::ExtractToFolder), cx);
    until(cx, has_dialog);
    cx.simulate_input("wrong");
    cx.simulate_keystrokes("enter");
    until(cx, |cx| has_dialog(cx) && format!("{:?}", spoken(cx)).contains("That password was wrong"));
    cx.simulate_input("right");
    click("transfers-yes", cx);
    until(cx, |_| fs::read_to_string(work.join(r"locked\one.txt")).is_ok_and(|text| text == "one"));
    until(cx, |cx| !has_dialog(cx));

    // A test always says how it went.
    run(&view, Command::Work(FileWork::Test(vec![archive.clone()])), cx);
    until(cx, |cx| format!("{:?}", spoken(cx)).contains("locked.zip: nothing is damaged"));
}

#[gpui::test]
fn escape_at_the_password_leaves_everything_as_it_was(cx: &mut TestAppContext) {
    if !has_plugin() {
        return;
    }
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("work")));
    let work = folder.0.join("work");
    fs::write(work.join("one.txt"), "one").unwrap();
    run(&view, pack(vec![work.join("one.txt")], &work.join("locked.zip"), Some("right")), cx);
    until(cx, |cx| selected(&view, cx) == ["locked.zip"]);
    run(&view, Command::Action(ActionId::ExtractToFolder), cx);
    until(cx, has_dialog);
    cx.simulate_keystrokes("escape");
    until(cx, |cx| !has_dialog(cx) && view.read_with(cx, |view, cx| view.transfers.read(cx).running() == 0));
    let mut names: Vec<_> = fs::read_dir(&work).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["locked.zip", "one.txt"]);
}

/// Takes all messages away, because the same one twice is shown once.
fn no_messages(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.clear_notifications(cx));
    until(cx, |cx| {
        cx.executor().advance_clock(Duration::from_secs(1));
        messages(cx) == 0
    });
}

#[gpui::test]
fn work_that_needs_files_on_the_disk_says_so_and_many_names_can_change(cx: &mut TestAppContext) {
    if !has_plugin() {
        return;
    }
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("work")));
    let work = folder.0.join("work");
    fs::create_dir(work.join("trip")).unwrap();
    fs::write(work.join(r"trip\one.txt"), "one").unwrap();
    fs::write(work.join("two.txt"), "two").unwrap();
    let archive = work.join("trip.zip");
    run(&view, pack(vec![work.join("trip"), work.join("two.txt")], &archive, None), cx);
    until(cx, |cx| selected(&view, cx) == ["trip.zip"]);
    run(&view, Command::Go(Place::Folder(archive.clone())), cx);
    until(cx, |cx| view.update(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown) == 2);
    run(&view, Command::Action(ActionId::SelectAll), cx);

    let own = OwnCommand { name: "Any".into(), program: "no-such-program".into(), arguments: String::new() };
    let refused = [Command::Action(ActionId::PutOnShelf), Command::Action(ActionId::Checksums), Command::RunOwn(own)];
    for command in refused {
        no_messages(cx);
        run(&view, command.clone(), cx);
        assert_eq!(messages(cx), 1, "{command:?}");
    }
    no_messages(cx);
    assert!(view.read_with(cx, |view, _| view.cover().is_none()));

    // A file held over a folder of the archive opens it. The shelf does not take what is only in an archive.
    run(&view, Command::Action(ActionId::ClearSelection), cx);
    let (row, file) = folder_and_below(&view, cx);
    drag_ours(MouseButton::Left, file, row, cx);
    let shelf = cx.debug_bounds("shelf").unwrap().center();
    cx.simulate_mouse_move(shelf, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(shelf, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(messages(cx), 1);
    drag_ours(MouseButton::Left, file, row, cx);
    until(cx, |cx| {
        cx.executor().advance_clock(HOLD);
        place(&view, cx) == Place::Folder(archive.join("trip"))
    });
    cx.simulate_mouse_up(row, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();

    // Nothing is renamed here, because that would use the Recycle Bin.
    run(&view, Command::Go(Place::Folder(archive)), cx);
    until(cx, |cx| view.update(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown) == 2);
    run(&view, Command::Action(ActionId::SelectAll), cx);
    run(&view, Command::Action(ActionId::Rename), cx);
    assert!(view.read_with(cx, |view, _| matches!(view.cover(), Some(CoverPage::Rename(_)))));
}
