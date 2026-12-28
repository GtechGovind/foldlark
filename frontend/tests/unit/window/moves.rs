//! What must survive when tabs, windows and answers cross each other.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use backend_core::{
    actions::ActionId,
    logs::{Job, events},
    navigation::{Place, Tool},
    settings::{SameName, Settings},
};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};

use super::{
    MainWindow,
    sidebar::sections::Section,
    tests::{go, messages, place, run, selected, spoken, start, until, windows},
};
use crate::{
    app::{Backend, Command, FileWork, change_settings},
    menus,
};

/// Selects "b.txt" in the active pane, once the folder is loaded.
fn select_b(view: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    let folder = view.read_with(cx, |view, _| view.active_pane().unwrap().shown_folder().unwrap().clone());
    folder.update(cx, |folder, cx| folder.select_name("b.txt".into(), false, cx));
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).selected == 1));
}

fn with_files(folder: PathBuf) -> PathBuf {
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(folder.join(name), "test").unwrap();
    }
    folder
}

#[gpui::test]
fn a_tab_in_the_background_moves_with_its_selection(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("one"))));
    select_b(&view, cx);
    let id = view.read_with(cx, |view, _| view.tabs.active().unwrap().id());
    cx.simulate_keystrokes("ctrl-shift-p ctrl-t");
    cx.update(|window, cx| view.update(cx, |view, cx| view.pull_out(id, None, window, cx)));
    cx.run_until_parked();
    let (_, moved) = windows(cx).into_iter().find(|(_, other)| *other != view).unwrap();
    let names =
        moved.read_with(cx, |moved, _| moved.tabs.active().unwrap().panes.active().current().selection.names.clone());
    assert_eq!(names, ["b.txt"]);
}

#[gpui::test]
fn a_late_answer_does_not_pull_the_user_back(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let one = folder.make("one");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.run(Command::Open(vec![one]), window, cx);
            // Before the answer can arrive.
            view.run(Command::Action(ActionId::OpenRecycleBin), window, cx);
        });
    });
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert_eq!(place(&view, cx), Place::RecycleBin);
}

#[gpui::test]
fn the_shortcuts_of_the_window_work_in_the_file_list(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let two = with_files(folder.make("two"));
    run(&view, Command::GoInNewTab(Place::Folder(two.clone())), cx);
    cx.simulate_keystrokes("ctrl-tab");
    select_b(&view, cx);
    cx.simulate_keystrokes("ctrl-shift-pageup");
    let first = view.read_with(cx, |view, _| view.tabs.all()[0].panes.active().current().place.clone());
    assert_eq!(first, Place::Folder(two));
}

fn change(cx: &mut VisualTestContext, change: impl FnOnce(&mut Settings) + 'static) {
    cx.update(|_, cx| crate::app::change_settings(change, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn own_keys_work_at_once_also_letters_and_two_after_each_other(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("two"))));
    let tabs = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.tabs.all().len());
    select_b(&view, cx);
    change(cx, |settings| {
        let keys = |list: &[&str]| list.iter().map(|keys| keys.to_string()).collect::<Vec<_>>();
        settings.keys.insert("new_tab".into(), keys(&["ctrl+j ctrl+t"]));
        settings.keys.insert("go_up".into(), keys(&["u"]));
        settings.keys.insert("split_panes".into(), keys(&["ctrl+t"]));
    });
    cx.simulate_keystrokes("ctrl-j");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("begun-keys").is_some());
    // Another key is its own press, and does what it always does.
    cx.simulate_keystrokes("escape");
    assert_eq!((tabs(cx), view.read_with(cx, |view, _| view.begun.is_some())), (1, false));
    cx.simulate_keystrokes("ctrl-j");
    cx.executor().advance_clock(Duration::from_secs(4));
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.begun.is_none()), "nobody waits for ever");
    // The letter goes up instead of jumping to a file.
    cx.simulate_keystrokes("u");
    assert_eq!(place(&view, cx), Place::Folder(folder.0.clone()));
    cx.simulate_keystrokes("ctrl-j ctrl-t");
    assert_eq!(tabs(cx), 2);
}

#[gpui::test]
fn without_home_every_way_leads_elsewhere(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    change(cx, |settings| settings.show_home = false);
    let downloads = cx.update(|_, cx| Backend::engine(cx).shell.downloads()).unwrap();
    cx.simulate_keystrokes("ctrl-t");
    assert_eq!(place(&view, cx), Place::Folder(downloads.clone()));
    run(&view, Command::Action(ActionId::OpenRecycleBin), cx);
    run(&view, Command::Action(ActionId::GoHome), cx);
    assert_eq!(place(&view, cx), Place::Folder(downloads));
    // Above a drive there was only Home.
    go(&view, Path::new(r"C:\"), cx);
    run(&view, Command::Action(ActionId::GoUp), cx);
    assert_eq!(place(&view, cx), Place::Folder(r"C:\".into()));
    assert!(spoken(cx).iter().all(|node| node["label"] != "Home"));
}

#[gpui::test]
fn the_path_can_be_typed_in_the_smallest_window(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    cx.simulate_resize(size(px(640.), px(400.)));
    cx.simulate_keystrokes("ctrl-l");
    let address = cx.debug_bounds("address").unwrap();
    assert!(address.size.width > px(400.), "{address:?}");
}

#[gpui::test]
fn a_start_with_a_folder_that_is_gone_shows_home_and_a_file_its_folder(cx: &mut TestAppContext) {
    let (folder, first, cx) = start(cx, |_| Place::Home);
    let one = with_files(folder.make("one"));
    for (named, shown) in [(folder.0.join("gone"), Place::Home), (one.join("b.txt"), Place::Folder(one.clone()))] {
        let old: Vec<_> = windows(cx).into_iter().map(|(_, view)| view).collect();
        cx.update(|_, cx| {
            cx.defer(move |cx| super::open(Place::Folder(named), Job::start(events::APP_WINDOW), cx).detach())
        });
        cx.run_until_parked();
        let (_, view) = windows(cx).into_iter().find(|(_, view)| !old.contains(view)).unwrap();
        until(cx, |cx| place(&view, cx) == shown);
    }
    assert_eq!((place(&first, cx), messages(cx)), (Place::Home, 0));
}

#[gpui::test]
fn every_window_shows_the_same_sections(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    run(&view, Command::Action(ActionId::NewWindow), cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.change_sections(|sections| sections.move_to(Section::Drives, Section::Pinned), window, cx);
        });
    });
    cx.run_until_parked();
    for (_, view) in windows(cx) {
        assert_eq!(view.read_with(cx, |view, _| view.sidebar.sections.0[0].section), Section::Drives);
    }
}

#[gpui::test]
fn the_right_click_menu_appears(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("one"))));
    select_b(&view, cx);
    run(&view, Command::ShowMenu(point(px(400.), px(200.))), cx);
    until(cx, |cx| spoken(cx).iter().any(|node| node["role"] == "MenuItem"));
}

#[gpui::test]
fn the_preview_starts_again_only_for_another_file(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("one"))));
    select_b(&view, cx);
    cx.simulate_keystrokes("space");
    let (preview, list) = view
        .read_with(cx, |view, _| (view.preview.clone(), view.active_pane().unwrap().shown_folder().unwrap().clone()));
    assert!(preview.read_with(cx, |preview, _| preview.is_open()));
    // The file is read by now, so nothing but us changes the preview.
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    let changes = std::rc::Rc::new(std::cell::Cell::new(0));
    let _watch = cx.update(|_, cx| {
        let changes = changes.clone();
        cx.observe(&preview, move |_, _| changes.set(changes.get() + 1))
    });
    list.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(changes.get(), 0);
    list.update(cx, |list, cx| list.select_name("c.txt".into(), false, cx));
    until(cx, |_| changes.get() > 0);
}

#[gpui::test]
fn the_selection_and_the_preview_can_be_shared(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("one"))));
    select_b(&view, cx);
    let heard = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
    };
    cx.simulate_accessibility_activation();
    cx.simulate_keystrokes("ctrl-shift-s");
    assert!(heard(cx).contains("Share b.txt"));
    // Escape gives the keyboard back to the files.
    cx.simulate_keystrokes("escape");
    assert!(!heard(cx).contains("Share b.txt"));
    cx.simulate_keystrokes("space");
    let preview = view.read_with(cx, |view, _| view.preview.clone());
    until(cx, |cx| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("preview-share").is_some()
    });
    let at = cx.debug_bounds("preview-share").unwrap().center();
    cx.simulate_click(at, gpui::Modifiers::default());
    assert!(heard(cx).contains("Share b.txt"));
    assert!(!preview.read_with(cx, |preview, _| preview.is_open()));
}

#[gpui::test]
fn closing_the_last_tab_closes_only_its_window(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    run(&view, Command::Action(ActionId::NewWindow), cx);
    assert_eq!(cx.windows().len(), 2);
    cx.simulate_keystrokes("ctrl-w");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
}

#[gpui::test]
fn file_work_shows_its_result_where_the_user_is(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("one"))));
    let one = folder.0.join("one");
    let selected = |cx: &mut VisualTestContext| cx.update(|_, cx| view.update(cx, |view, cx| view.selected(cx)));
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).shown > 0));

    run(&view, Command::Action(ActionId::NewFolder), cx);
    until(cx, |cx| selected(cx) == [one.join("New folder")]);
    until(cx, |cx| {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| view.focus_now(window, cx) == backend_core::actions::Focus::TextBox)
        })
    });
    cx.simulate_input("Better");
    cx.simulate_keystrokes("enter");
    until(cx, |cx| one.join("Better").is_dir() && selected(cx) == [one.join("Better")]);

    run(&view, Command::Action(ActionId::Undo), cx);
    until(cx, |_| one.join("New folder").is_dir());
}

#[gpui::test]
fn a_small_window_shows_the_progress_card_beside_the_narrow_sidebar(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("to")));
    let (from, to) = (folder.make("from").join("a.txt"), folder.make("to"));
    fs::write(&from, "new").unwrap();
    fs::write(to.join("a.txt"), "old").unwrap();
    cx.simulate_resize(size(px(700.), px(500.)));
    // It waits for an answer, so it runs for as long as we look.
    run(&view, Command::Work(FileWork::Copy { items: vec![from], to }), cx);
    until(cx, |cx| cx.debug_bounds("transfers-conflict").is_some());
    cx.simulate_keystrokes("escape");
    until(cx, |cx| cx.debug_bounds("transfers-panel").is_some());
    let panel = cx.debug_bounds("transfers-panel").unwrap();
    assert!(panel.left() >= px(0.) && panel.right() <= px(700.) && panel.top() >= px(0.), "{panel:?}");
    let hide = cx.debug_bounds("transfers-hide").unwrap().center();
    cx.simulate_click(hide, Modifiers::default());
    until(cx, |cx| cx.debug_bounds("transfers-card").is_some());
    let card = cx.debug_bounds("transfers-card").unwrap();
    assert!(card.left() >= px(60.) && card.right() <= px(700.) && card.bottom() <= px(500.), "{card:?}");
}

#[gpui::test]
fn what_was_pasted_is_selected_unless_the_user_went_on(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("one"))));
    let (one, from) = (folder.make("one"), folder.make("from"));
    for name in ["new 1.txt", "new 2.txt", "late.txt"] {
        fs::write(from.join(name), name).unwrap();
    }
    let selected = |view: &MainWindow, cx: &gpui::Context<MainWindow>| -> Vec<String> {
        let items = view.selected(cx).into_iter();
        items.map(|item| item.file_name().unwrap().to_string_lossy().into_owned()).collect()
    };
    select_b(&view, cx);
    let paste = |cx: &mut VisualTestContext, names: &[&str]| {
        let work = FileWork::Copy { items: names.iter().map(|name| from.join(name)).collect(), to: one.clone() };
        run(&view, Command::Work(work), cx);
    };
    paste(cx, &["new 1.txt", "new 2.txt"]);
    until(cx, |cx| view.update(cx, |view, cx| selected(view, cx) == ["new 1.txt", "new 2.txt"]));

    paste(cx, &["late.txt"]);
    // Before the copy can end here, because the window hears of it only now and then.
    select_b(&view, cx);
    until(cx, |cx| view.read_with(cx, |view, cx| view.transfers.read(cx).running() == 0));
    until(cx, |_| one.join("late.txt").exists());
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(10));
        cx.run_until_parked();
    }
    view.update(cx, |view, cx| assert_eq!(selected(view, cx), ["b.txt"]));
}

#[gpui::test]
fn a_renamed_file_stays_selected_when_its_name_was_taken(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("one"))));
    select_b(&view, cx);
    cx.update(|_, cx| change_settings(|settings| settings.same_name = SameName::KeepBoth, cx));
    let one = folder.make("one");
    // Of two equal files, nothing would be done.
    fs::write(one.join("a.txt"), "another").unwrap();
    run(&view, Command::Work(FileWork::Rename { item: one.join("b.txt"), name: "a.txt".into() }), cx);
    until(cx, |cx| selected(&view, cx) == [one.join("a (2).txt")]);
}

#[gpui::test]
fn work_that_ends_leaves_another_selection_alone(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(with_files(folder.make("one"))));
    select_b(&view, cx);
    let one = folder.make("one");
    let split = || Command::Work(FileWork::Split { item: one.join("c.txt"), size: 1 });
    let is_idle =
        |view: &Entity<MainWindow>, cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.began.is_empty());
    // The user goes on to another file.
    cx.update(|window, cx| view.update(cx, |view, cx| view.run(split(), window, cx)));
    cx.simulate_keystrokes("home");
    until(cx, |cx| is_idle(&view, cx));
    assert_eq!(selected(&view, cx), [one.join("a.txt")]);
    for part in fs::read_dir(&one).unwrap().map(|part| part.unwrap().path()) {
        if !part.extension().is_some_and(|kind| kind == "txt") {
            fs::remove_file(part).unwrap();
        }
    }
    // The menu of a file is open.
    cx.simulate_keystrokes("shift-f10");
    until(cx, |cx| cx.update(|window, cx| menus::is_open(window, cx)));
    cx.update(|window, cx| view.update(cx, |view, cx| view.run(split(), window, cx)));
    until(cx, |cx| is_idle(&view, cx));
    assert_eq!(selected(&view, cx), [one.join("a.txt")]);
}

#[gpui::test]
fn after_a_click_on_the_search_the_keys_reach_the_files_again(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    fs::write(folder.0.join("one").join("a.txt"), "a").unwrap();
    until(cx, |cx| {
        view.update(cx, |view, cx| view.active_pane().unwrap().shown_folder().unwrap().read(cx).facts().shown == 1)
    });
    let search = cx.debug_bounds("search").unwrap().center();
    cx.simulate_click(search, Modifiers::none());
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, cx| view.palette.read(cx).is_open()));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(view.update(cx, |view, cx| view.selected(cx)).len(), 1);
}

#[gpui::test]
fn f5_reads_every_page_of_the_pc_again(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    for tool in [Tool::ThisPc, Tool::Libraries, Tool::Changes] {
        run(&view, Command::Go(Place::Tool(tool.clone())), cx);
        cx.run_until_parked();
        cx.simulate_keystrokes("f5");
        cx.run_until_parked();
        assert_eq!(place(&view, cx), Place::Tool(tool));
    }
}
