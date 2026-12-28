//! Address bar, history, panes, sidebar, keys, and what a screen reader hears.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use backend_core::{
    actions::{ActionId, Focus},
    items::SortBy,
    logs::{Job, events},
    navigation::{Place, Side, Tool},
    settings::{Backspace, NewTab, OpensIn, Settings},
};
use backend_engine::Running;
use gpui::{Entity, Modifiers, MouseButton, NavigationDirection, TestAppContext, VisualTestContext, point, px};
use gpui_component::WindowExt;

use super::{
    MainWindow,
    sidebar::sections::{Section, Sections},
    tests::{all_named, go, messages, place, run, spoken, start, until},
};
use crate::app::{Backend, Command};

fn press_side_button(direction: NavigationDirection, cx: &mut VisualTestContext) {
    let at = point(px(500.), px(300.));
    cx.simulate_mouse_down(at, MouseButton::Navigate(direction), Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Navigate(direction), Modifiers::default());
}

#[gpui::test]
fn back_forward_and_up_work_by_key_and_side_button(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make(r"one\two");
    go(&view, &inside, cx);
    cx.simulate_keystrokes("alt-up");
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("one")));
    cx.simulate_keystrokes("alt-left");
    assert_eq!(place(&view, cx), Place::Folder(inside.clone()));
    press_side_button(NavigationDirection::Back, cx);
    assert_eq!(place(&view, cx), Place::Home);
    press_side_button(NavigationDirection::Forward, cx);
    assert_eq!(place(&view, cx), Place::Folder(inside));
    cx.simulate_keystrokes("alt-right alt-home");
    assert_eq!(place(&view, cx), Place::Home);
}

#[gpui::test]
fn a_deleted_folder_in_the_history_leads_to_the_nearest_one(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let deep = folder.make(r"one\two\three");
    go(&view, &deep, cx);
    cx.simulate_keystrokes("alt-home");
    std::fs::remove_dir_all(folder.0.join(r"one\two")).unwrap();
    cx.simulate_keystrokes("alt-left");
    let nearest = Place::Folder(folder.0.join("one"));
    until(cx, |cx| place(&view, cx) == nearest);
    assert_eq!(messages(cx), 1);
}

#[gpui::test]
fn a_typed_path_is_cleaned_and_a_wrong_one_can_be_corrected(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let one = folder.make("one");
    std::fs::write(one.join("file.txt"), "test").unwrap();
    let is_typing = |view: &Entity<MainWindow>, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let is_box = window.has_focused_input(cx);
            view.update(cx, |view, cx| view.focus_now(window, cx) == Focus::TextBox && is_box)
        })
    };
    cx.simulate_keystrokes("alt-d");
    assert!(is_typing(&view, cx));
    // Escape puts the parts back and changes nothing.
    cx.simulate_input("half a pa");
    cx.simulate_keystrokes("escape");
    assert!(!is_typing(&view, cx));
    assert_eq!(place(&view, cx), Place::Home);

    cx.simulate_keystrokes("alt-d");
    cx.simulate_input(&format!("  \"{}\"  ", one.display()));
    cx.simulate_keystrokes("enter");
    until(cx, |cx| place(&view, cx) == Place::Folder(one.clone()));
    assert!(!is_typing(&view, cx));

    // The old path is selected, so typing replaces it.
    cx.simulate_keystrokes("alt-d");
    cx.simulate_input(&one.join("gone").to_string_lossy());
    cx.simulate_keystrokes("enter");
    until(cx, |cx| messages(cx) == 1);
    assert!(is_typing(&view, cx));
    assert_eq!(place(&view, cx), Place::Folder(one.clone()));

    // A file is shown in its folder.
    cx.simulate_keystrokes("ctrl-a");
    go(&view, &folder.0, cx);
    cx.simulate_keystrokes("alt-d");
    cx.simulate_input(&one.join("file.txt").to_string_lossy());
    cx.simulate_keystrokes("enter");
    until(cx, |cx| place(&view, cx) == Place::Folder(one.clone()));
}

#[gpui::test]
fn the_arrow_of_a_part_lists_the_folders_beside_it(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let two = folder.make("two");
    let one = folder.0.join("one");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.show_beside(one, point(px(300.), px(80.)), window, cx));
    });
    until(cx, |cx| {
        view.read_with(cx, |view, _| view.address.places.as_ref().is_some_and(|menu| menu.element().is_some()))
    });
    // "data", "one" and "two", in this order.
    cx.simulate_keystrokes("down down down enter");
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Place::Folder(two));
    assert!(view.read_with(cx, |view, _| view.address.places.is_none()));
}

#[gpui::test]
fn panes_split_switch_and_close(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    // Nothing to switch to yet.
    cx.simulate_keystrokes("f6");
    assert_eq!(messages(cx), 1);
    cx.simulate_keystrokes("ctrl-shift-p");
    let side = |view: &Entity<MainWindow>, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| view.active_panes().map(|panes| (panes.is_split(), panes.active_side())))
    };
    assert_eq!(side(&view, cx), Some((true, Side::Left)));
    // Both show the same folder, so moving there makes no sense.
    cx.update(|window, cx| view.update(cx, |view, cx| view.send_across(true, window, cx)));
    assert_eq!(messages(cx), 2);
    let two = folder.make("two");
    cx.simulate_keystrokes("f6");
    go(&view, &two, cx);
    let has = |label: &str, cx: &mut VisualTestContext| spoken(cx).iter().any(|node| node["label"] == label);
    assert!(has("Right side, active", cx) && has("Left side", cx));
    cx.simulate_keystrokes("f6");
    assert_eq!(side(&view, cx), Some((true, Side::Left)));
    assert_eq!(place(&view, cx), Place::Folder(folder.0.join("one")));
    // Clicking the other side makes it active.
    cx.simulate_click(point(px(900.), px(400.)), Modifiers::default());
    assert_eq!(side(&view, cx), Some((true, Side::Right)));
    // One side again, and it is the active one that stays.
    cx.simulate_keystrokes("ctrl-shift-p");
    assert_eq!(side(&view, cx), Some((false, Side::Left)));
    assert_eq!(place(&view, cx), Place::Folder(two));
}

#[gpui::test]
fn blocked_actions_say_why_and_text_boxes_keep_their_keys(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    // Nothing is selected, which is plain to see.
    cx.simulate_keystrokes("delete alt-right");
    assert_eq!(messages(cx), 0);
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(messages(cx), 1);
    cx.simulate_keystrokes("alt-d ctrl-z ctrl-y");
    assert_eq!(messages(cx), 1);
    // A key for the whole window works there too.
    cx.simulate_keystrokes("ctrl-t");
    assert_eq!(view.read_with(cx, |view, _| view.tabs.all().len()), 2);
}

#[gpui::test]
fn the_sidebar_shows_drives_and_pins_and_remembers_its_sections(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    until(cx, |cx| view.read_with(cx, |view, _| !view.sidebar.drives.is_empty()));
    let (one, two) = (folder.make("one"), folder.make("two"));
    run(&view, Command::Pin(one.clone()), cx);
    until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.pins.len() == 1));
    run(&view, Command::Pin(two.clone()), cx);
    until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.pins.len() == 2));
    cx.update(|window, cx| view.update(cx, |view, cx| view.move_pin(&two, 0, window, cx)));
    until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.pins[0].path == two));
    run(&view, Command::Unpin(two.clone()), cx);
    until(cx, |cx| view.read_with(cx, |view, _| view.sidebar.pins.len() == 1));
    // Home shows it too, but only the sidebar says whether we are there.
    let has_pin = |cx: &mut VisualTestContext| {
        spoken(cx).iter().any(|node| node["label"] == "one" && node["selected"].is_boolean())
    };
    assert!(has_pin(cx));

    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.change_sections(
                |sections| {
                    sections.move_to(Section::Drives, Section::Pinned);
                    sections.change(Section::Pinned, |shown| shown.is_folded = true);
                },
                window,
                cx,
            );
        });
    });
    assert!(!has_pin(cx));
    let file = folder.0.join(r"data\settings.json");
    until(cx, |_| std::fs::read_to_string(&file).is_ok_and(|text| text.contains("sidebar")));
    let saved = cx.update(|_, cx| Backend::engine(cx).settings.read(Sections::read));
    assert_eq!(saved, view.read_with(cx, |view, _| view.sidebar.sections.clone()));
}

#[gpui::test]
fn long_work_never_holds_up_the_window(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    let stopped = Arc::new(AtomicBool::new(false));
    let job = Running::<()>::start("ten seconds", {
        let stopped = stopped.clone();
        move |_, cancel| {
            for _ in 0..1000 {
                if cancel.is_stopped() {
                    stopped.store(true, Ordering::Relaxed);
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    })
    .unwrap();
    cx.simulate_keystrokes("ctrl-t alt-d escape");
    assert_eq!(view.read_with(cx, |view, _| view.tabs.all().len()), 2);
    assert!(!stopped.load(Ordering::Relaxed));
    drop(job);
    until(cx, |_| stopped.load(Ordering::Relaxed));
}

/// Everything that can be pressed or typed in must say what it is.
#[gpui::test]
fn every_control_has_a_role_and_a_name(cx: &mut TestAppContext) {
    let job = Job::start(events::A11Y_CHECK);
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    run(&view, Command::Pin(folder.0.join("one")), cx);
    until(cx, |cx| view.read_with(cx, |view, _| !view.sidebar.pins.is_empty() && !view.sidebar.drives.is_empty()));
    let mut checked = 0u64;
    for keys in ["f5", "ctrl-shift-p", "ctrl-t", "alt-d"] {
        cx.simulate_keystrokes(keys);
        checked += all_named(cx, keys);
    }
    assert!(checked > 60);
    job.done(Some(checked));
}

#[gpui::test]
fn everything_stays_in_place_at_every_scale(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(cx, |_| Place::Home);
    let before = cx.debug_bounds("tab-0").unwrap();
    for scale in [1., 1.5, 2.] {
        cx.simulate_scale_factor_change(scale);
        cx.run_until_parked();
        assert_eq!(cx.update(|window, _| window.scale_factor()), scale);
        let now = cx.debug_bounds("tab-0").unwrap();
        // Rounding to whole pixels moves things by one at most.
        assert!((now.size.width - before.size.width).abs() <= px(1.), "{now:?} {before:?}");
        assert_eq!(now.size.height, before.size.height);
    }
}

#[gpui::test]
fn copying_and_moving_go_to_the_transfers_only_when_allowed(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    let now = |cx: &mut VisualTestContext| cx.update(|_, cx| view.update(cx, |view, cx| view.situation(false, cx)));
    let home = now(cx);
    assert!(!home.in_folder && !home.can_go_back && !home.can_go_up && !home.can_paste);
    run(&view, Command::Action(ActionId::OpenRecycleBin), cx);
    let bin = now(cx);
    assert!(bin.in_recycle_bin && bin.can_go_back && !bin.in_folder);
}

#[gpui::test]
fn backspace_goes_back_or_up_as_the_user_likes(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let (one, inner) = (folder.make("one"), folder.make("one/inner"));
    go(&view, &inner, cx);
    go(&view, &folder.make("two"), cx);
    cx.simulate_keystrokes("backspace");
    assert_eq!(place(&view, cx), Place::Folder(inner.clone()));
    cx.update(|_, cx| Backend::engine(cx).settings.change(|settings| settings.backspace = Backspace::Up)).unwrap();
    cx.simulate_keystrokes("backspace");
    assert_eq!(place(&view, cx), Place::Folder(one));
}

#[gpui::test]
fn help_opens_and_closes_by_key_and_settings_once_as_a_tab(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let is_open = |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
    cx.simulate_keystrokes("f1");
    assert!(is_open(cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!is_open(cx));
    cx.simulate_keystrokes("ctrl-, ctrl-shift-tab ctrl-,");
    assert_eq!(place(&view, cx), Place::Settings);
    assert_eq!(view.read_with(cx, |view, _| view.tabs.all().len()), 2);
}

#[gpui::test]
fn two_folders_side_by_side_are_sorted_each_for_itself(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let sorted_by_size = |side, cx: &mut VisualTestContext| {
        view.read_with(cx, |view, cx| {
            let pane = &view.panes[&(view.tabs.active().unwrap().id(), side)];
            pane.shown_folder().unwrap().read(cx).view(cx).order.by == SortBy::Size
        })
    };
    run(&view, Command::Action(ActionId::SplitPanes), cx);
    go(&view, &folder.0.join("one"), cx);
    // A side that is still opening would open with what the other one remembers for this folder.
    let is_here = |view: &MainWindow, cx: &gpui::App| view.panes.values().all(|pane| !pane.facts(cx).is_loading);
    until(cx, |cx| view.read_with(cx, is_here));
    run(&view, Command::Action(ActionId::SortBySize), cx);
    assert_eq!([Side::Left, Side::Right].map(|side| sorted_by_size(side, cx)), [true, false]);
    assert!(cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.sort_by != SortBy::Size)));
    // Another setting does not bring them together, but the same setting does.
    let set = |change: fn(&mut Settings), cx: &mut VisualTestContext| {
        cx.update(|_, cx| crate::app::change_settings(change, cx));
        cx.run_until_parked();
    };
    set(|settings| settings.show_endings = false, cx);
    assert_eq!([Side::Left, Side::Right].map(|side| sorted_by_size(side, cx)), [true, false]);
    set(|settings| settings.sort_by = SortBy::Size, cx);
    assert_eq!([Side::Left, Side::Right].map(|side| sorted_by_size(side, cx)), [true, true]);
}

#[gpui::test]
fn the_window_obeys_what_the_user_set(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let one = Place::Folder(folder.0.join("one"));
    let tabs = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.tabs.all().len());
    let set = |change: fn(&mut Settings), cx: &mut VisualTestContext| {
        cx.update(|_, cx| Backend::engine(cx).settings.change(change)).unwrap();
    };
    cx.simulate_keystrokes("ctrl-t");
    assert_eq!(place(&view, cx), Place::Home);
    cx.simulate_keystrokes("ctrl-w");
    set(|settings| settings.new_tab = NewTab::SameFolder, cx);
    cx.simulate_keystrokes("ctrl-t");
    assert_eq!((place(&view, cx), tabs(cx)), (one.clone(), 2));

    run(&view, Command::GoAside(Place::RecycleBin), cx);
    assert_eq!((place(&view, cx), tabs(cx), cx.windows().len()), (one.clone(), 3, 1));
    set(|settings| settings.middle_click = OpensIn::Window, cx);
    run(&view, Command::GoAside(Place::RecycleBin), cx);
    assert_eq!((tabs(cx), cx.windows().len()), (3, 2));

    let inside = folder.make("one/inside");
    go(&view, &inside, cx);
    set(|settings| settings.side_buttons = false, cx);
    press_side_button(NavigationDirection::Back, cx);
    assert_eq!(place(&view, cx), Place::Folder(inside));
}

#[gpui::test]
fn photos_and_the_page_for_cameras_are_places_like_others(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let photos = folder.make("photos");
    std::fs::write(photos.join("IMG_20190305_101112.jpg"), "photo").unwrap();
    let chosen = photos.to_string_lossy().into_owned();
    cx.update(|_, cx| Backend::engine(cx).settings.change(|settings| settings.photo_folders = vec![chosen])).unwrap();

    run(&view, Command::Action(ActionId::OpenPhotos), cx);
    assert_eq!(place(&view, cx), Place::Photos);
    let select_all = |cx: &mut VisualTestContext| run(&view, Command::Action(ActionId::SelectAll), cx);
    until(cx, |cx| {
        select_all(cx);
        !view.update(cx, |view, cx| view.selected(cx)).is_empty()
    });
    // The photo can be used from here as in its folder.
    let now = view.update(cx, |view, cx| view.situation(false, cx));
    for action in [ActionId::Copy, ActionId::Rename, ActionId::Delete] {
        assert_eq!(action.action().blocked_by(&now), None, "{action:?}");
    }
    assert!(ActionId::NewFolder.action().blocked_by(&now).is_some());
    let photo = view.update(cx, |view, cx| view.selected(cx)).remove(0);
    assert_eq!(photo, photos.join("IMG_20190305_101112.jpg"));
    run(&view, Command::Reveal(photo), cx);
    assert_eq!(place(&view, cx), Place::Folder(photos));
    run(&view, Command::Action(ActionId::GoBack), cx);
    assert_eq!(place(&view, cx), Place::Photos);

    run(&view, Command::Action(ActionId::ImportPhotos), cx);
    assert_eq!(place(&view, cx), Place::Tool(Tool::Import));
    let has_page = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| view.panes.values().any(|pane| pane.shown_tool().is_some()))
    };
    assert!(has_page(cx));
    run(&view, Command::Action(ActionId::GoUp), cx);
    assert_eq!(place(&view, cx), Place::Photos);
    assert!(!has_page(cx), "nobody watches for cameras any more");
}

#[gpui::test]
fn one_key_copies_and_another_moves_to_the_other_pane(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (from, to) = (folder.make("from"), folder.make("to"));
    std::fs::write(from.join("a.txt"), "a").unwrap();
    go(&view, &to, cx);
    cx.simulate_keystrokes("ctrl-shift-p");
    cx.simulate_keystrokes("f6");
    go(&view, &from, cx);
    let shown = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, cx| view.active_pane().is_some_and(|pane| pane.facts(cx).shown == 1))
    };
    until(cx, shown);
    cx.simulate_keystrokes("ctrl-a shift-f5");
    // The copy is there before Windows lets go of it.
    until(cx, |_| std::fs::rename(to.join("a.txt"), to.join("b.txt")).is_ok());
    assert!(from.join("a.txt").exists());
    cx.simulate_keystrokes("shift-f6");
    until(cx, |_| to.join("a.txt").exists() && !from.join("a.txt").exists());
}
