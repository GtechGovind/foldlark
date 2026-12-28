//! Walks every screen as a screen reader does. What can be pressed or typed in must say what it is.

use std::fs;

use backend_core::{actions::ActionId, navigation::Place};
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use gpui_component::WindowExt;

use super::{
    MainWindow,
    tests::{Folder, all_named, run, spoken, start, until},
};
use crate::{app::Command, menus};

const PAGES: [&str; 8] = [
    "settings.look",
    "settings.files",
    "settings.home",
    "settings.search",
    "settings.preview",
    "settings.keys",
    "settings.work",
    "settings.windows",
];

/// Without movements, which would go on as long as somebody looks: the clock stands still in tests.
fn still(cx: &mut TestAppContext) -> &mut TestAppContext {
    cx.update(|cx| cx.set_reduce_motion(true));
    cx
}

/// A window with one selected text file.
fn with_a_file(cx: &mut TestAppContext) -> (Folder, Entity<MainWindow>, &mut VisualTestContext) {
    let (folder, view, cx) = start(still(cx), |folder| {
        let inside = folder.make("one");
        fs::write(inside.join("a.txt"), "some text").unwrap();
        Place::Folder(inside)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    let list = view.read_with(cx, |view, _| view.active_pane().unwrap().shown_folder().unwrap().clone());
    until(cx, |cx| list.read_with(cx, |list, _| list.facts().shown == 1));
    list.update(cx, |list, cx| list.select_name("a.txt".into(), false, cx));
    until(cx, |cx| list.read_with(cx, |list, _| list.facts().selected == 1));
    (folder, view, cx)
}

#[gpui::test]
fn every_page_of_the_settings_says_what_it_has(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(still(cx), |_| Place::Settings);
    cx.simulate_resize(size(px(1200.), px(2000.)));
    cx.run_until_parked();
    for page in PAGES {
        let at = cx.debug_bounds(page).unwrap_or_else(|| panic!("{page} is not there")).center();
        cx.simulate_click(at, Modifiers::default());
        assert!(all_named(cx, page) > PAGES.len() as u64 + 5, "{page} has too little on it");
    }
}

#[gpui::test]
fn search_and_the_preview_say_what_they_have(cx: &mut TestAppContext) {
    let (_folder, view, cx) = with_a_file(cx);
    let window = all_named(cx, "the window");
    cx.simulate_keystrokes("ctrl-k");
    assert!(all_named(cx, "ctrl-k") > 3);
    cx.simulate_keystrokes("escape space");
    until(cx, |cx| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("preview-share").is_some()
    });
    assert!(all_named(cx, "the preview") > 3 && window > 20);
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |view, cx| view.preview.read(cx).is_open()));
}

#[gpui::test]
fn menus_say_what_their_rows_are(cx: &mut TestAppContext) {
    let (_folder, view, cx) = with_a_file(cx);
    let before = all_named(cx, "the window");
    let run = view.read_with(cx, |view, _| view.run.clone());
    let shown = view.update(cx, |view, cx| view.shown(cx));
    let all = [menus::arrange_menu(&shown), menus::column_menu(&shown.columns), menus::new_menu()];
    for (at, menu) in all.into_iter().enumerate() {
        let rows = menu.all().count() as u64;
        cx.update(|window, cx| menus::open(menu, point(px(300.), px(200.)), run.clone(), window, cx));
        cx.run_until_parked();
        assert!(all_named(cx, &format!("menu {at}")) >= rows.min(before), "menu {at}");
    }
}

#[gpui::test]
fn dialogs_say_what_they_ask(cx: &mut TestAppContext) {
    let (folder, view, cx) = with_a_file(cx);
    let dialogs = [
        (Command::Action(ActionId::ShowHelp), "Shortcuts"),
        (Command::Action(ActionId::DeleteForever), "Delete a.txt for good?"),
        (Command::ChooseColumns, "Columns"),
        (Command::EditServer(None), "Connect to a server"),
    ];
    for (command, name) in dialogs {
        run(&view, command, cx);
        until(cx, |cx| cx.update(|window, cx| window.has_active_dialog(cx)));
        assert!(all_named(cx, name) > 1);
        let is_named = spoken(cx).iter().any(|node| node["role"] == "Group" && node["label"] == name);
        assert!(is_named, "nobody says {name}");
        cx.update(|window, cx| window.close_all_dialogs(cx));
        cx.run_until_parked();
    }
    assert!(folder.0.join("one/a.txt").exists(), "nobody said yes");
}

/// Name of what has the keyboard, as a screen reader says it.
fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let json = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    let node = &tree["nodes"][tree["gpui_focus"].as_str()?]["aria"];
    Some(node["label"].as_str().unwrap_or_default().to_owned())
}

#[gpui::test]
fn tab_walks_through_every_screen_and_always_says_where_it_is(cx: &mut TestAppContext) {
    let (_folder, view, cx) = with_a_file(cx);
    cx.simulate_accessibility_activation();
    for place in [None, Some(Place::Home), Some(Place::Settings)] {
        if let Some(place) = place {
            run(&view, Command::GoInNewTab(place), cx);
            cx.simulate_keystrokes("ctrl-tab");
        }
        let mut stops = Vec::new();
        for _ in 0..40 {
            cx.simulate_keystrokes("tab");
            let name = focused(cx).expect("the keyboard is always somewhere");
            assert!(!name.trim().is_empty(), "a stop without a name after {stops:?}");
            stops.push(name);
        }
        stops.sort();
        stops.dedup();
        assert!(stops.len() > 8, "{stops:?}");
    }
}
