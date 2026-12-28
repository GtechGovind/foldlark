use backend_core::{
    actions::ActionId,
    navigation::{Place, Tool, remote_path},
    settings::Terminal,
};
use gpui::{TestAppContext, VisualTestContext};

use super::{offers::Row, place_named};
use crate::{
    app::{Backend, Command},
    window::tests::{messages, place, run, start, until},
};

/// The texts of the lines below the box.
fn shown(view: &gpui::Entity<crate::window::MainWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    let rows = cx.update(|_, cx| view.update(cx, |view, cx| view.offered(cx)));
    rows.iter().map(Row::text).collect()
}

#[gpui::test]
fn typing_offers_folders_and_goes_to_the_chosen_one(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    for name in ["apple", "april", "banana"] {
        folder.make(name);
    }
    cx.simulate_keystrokes("ctrl-l");
    // On Home there is no head, so the box has the top of the sheet for itself.
    assert!(cx.debug_bounds("address").is_some());
    cx.simulate_input(&format!(r"{}\ap", folder.0.display()));
    until(cx, |cx| shown(&view, cx).len() == 2);
    cx.simulate_keystrokes("down down enter");
    until(cx, |cx| place(&view, cx) == Place::Folder(folder.0.join("april")));
    cx.run_until_parked();
    assert!(cx.debug_bounds("address").is_none());
    cx.simulate_keystrokes("ctrl-l escape");
    assert!(cx.debug_bounds("address").is_none());
}

#[test]
fn places_are_found_by_the_name_they_have_on_screen() {
    assert_eq!(place_named(" this pc "), Some(Place::Tool(Tool::ThisPc)));
    assert_eq!(place_named("Recycle Bin"), Some(Place::RecycleBin));
    assert_eq!(place_named("Control Panel"), Some(Place::Tool(Tool::ControlPanel)));
    assert_eq!(place_named("Photos"), None);
}

#[gpui::test]
fn names_can_be_typed_as_addresses(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    let go = |cx: &mut VisualTestContext, text: &str| {
        cx.simulate_keystrokes("ctrl-l");
        cx.simulate_input(text);
        cx.simulate_keystrokes("enter");
    };
    go(cx, "Libraries");
    until(cx, |cx| place(&view, cx) == Place::Tool(Tool::Libraries));
    go(cx, "%SystemRoot%");
    let windows = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    until(cx, |cx| place(&view, cx) == Place::Folder(windows.clone()));
    // What cannot be found stays in the box, so that it can be put right.
    go(cx, "shell:NoSuchPlaceAnywhere");
    cx.run_until_parked();
    assert!(cx.debug_bounds("address").is_some());
    assert_eq!(place(&view, cx), Place::Folder(windows));
}

#[gpui::test]
fn names_of_windows_are_offered_and_open(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    cx.simulate_keystrokes("ctrl-l");
    cx.simulate_input("%systemr");
    until(cx, |cx| shown(&view, cx).iter().any(|text| text.eq_ignore_ascii_case(r"%systemroot%\")));
    // Tab writes the name, and then come the folders inside.
    cx.simulate_keystrokes("tab");
    cx.simulate_input("system3");
    until(cx, |cx| shown(&view, cx).iter().any(|text| text.to_lowercase().ends_with(r"\system32\")));
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("shell:wind");
    until(cx, |cx| shown(&view, cx).contains(&"shell:Windows".to_owned()));
    let at = shown(&view, cx).iter().position(|text| text == "shell:Windows").unwrap();
    cx.simulate_keystrokes(&vec!["down"; at + 1].join(" "));
    cx.simulate_keystrokes("enter");
    let windows = Place::Folder(std::env::var("SystemRoot").unwrap().into());
    until(cx, |cx| place(&view, cx) == windows);
}

#[gpui::test]
fn a_command_comes_before_a_file_of_its_name_and_waits_for_enter(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    std::fs::write(folder.0.join("one").join("cmd"), "x").unwrap();
    std::fs::write(folder.0.join("one").join("cmd.txt"), "x").unwrap();
    cx.simulate_keystrokes("ctrl-l");
    cx.simulate_input("cmd");
    until(cx, |cx| shown(&view, cx).len() == 3);
    let rows = cx.update(|_, cx| view.update(cx, |view, cx| view.offered(cx)));
    assert_eq!(rows[0], Row::Terminal(Terminal::CommandPrompt));
    assert!(view.read_with(cx, |view, _| view.address.is_typing()));
    // The file is still there to be chosen.
    cx.simulate_keystrokes("down down enter");
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).selected == 1));
    // On Home there is no folder to open a terminal in.
    run(&view, Command::Action(ActionId::GoHome), cx);
    cx.simulate_keystrokes("ctrl-l");
    cx.simulate_input("cmd");
    cx.run_until_parked();
    assert!(shown(&view, cx).is_empty());
}

#[gpui::test]
fn a_visited_folder_is_found_by_pieces_of_its_name(cx: &mut TestAppContext) {
    // Home would add what was used in Windows.
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("here")));
    let (rare, often) = (folder.make(r"alpha\holiday photos"), folder.make(r"beta\holiday plans"));
    let home = cx.update(|_, cx| Backend::engine(cx).home);
    for path in [&often, &rare, &often] {
        home.opened(path, true);
    }
    let engine = cx.update(|_, cx| Backend::engine(cx));
    until(cx, |_| {
        let seen = engine.places.visited().unwrap().next_blocking().unwrap();
        seen.first() == Some(&often) && seen.contains(&rare)
    });
    cx.simulate_keystrokes("ctrl-g");
    cx.simulate_input("holi");
    until(cx, |cx| shown(&view, cx).len() == 2);
    assert!(shown(&view, cx)[0].ends_with(r"holiday plans\"));
    cx.simulate_input(" ot");
    assert_eq!(shown(&view, cx).len(), 1);
    cx.simulate_keystrokes("enter");
    until(cx, |cx| place(&view, cx) == Place::Folder(rare.clone()));
    // Nothing fits: the text stays and a message says so.
    cx.simulate_keystrokes("ctrl-g");
    cx.simulate_input("zzz");
    cx.simulate_keystrokes("enter");
    assert_eq!(messages(cx), 1);
    assert!(view.read_with(cx, |view, _| view.address.is_typing()));
}

#[gpui::test]
fn a_copied_path_is_one_key_press_away_until_something_is_typed(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("here")));
    let copied = folder.make("copied");
    let offer = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("ctrl-l");
        view.update(cx, |view, cx| view.offer_copied(copied.clone(), cx));
        cx.run_until_parked();
    };
    offer(cx);
    assert!(cx.debug_bounds("suggestion-0").is_some());
    // Typing means another place.
    cx.simulate_input("x");
    assert!(view.read_with(cx, |view, _| view.address.offers.copied.is_none()));
    cx.simulate_keystrokes("escape");
    offer(cx);
    cx.simulate_keystrokes("enter");
    until(cx, |cx| place(&view, cx) == Place::Folder(copied.clone()));
    // Nobody needs an offer to stay, and nothing is kept once the box is gone.
    offer(cx);
    assert!(view.read_with(cx, |view, _| view.address.offers.copied.is_none()));
}

#[gpui::test]
fn no_terminal_is_offered_where_other_programs_cannot_work(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let on_disk = |cx: &mut VisualTestContext| view.update(cx, |view, cx| view.folder_on_disk(cx));
    until(cx, |cx| on_disk(cx) == Some(folder.0.join("one")));
    std::fs::write(folder.0.join("two.zip"), "not really").unwrap();
    for place in [remote_path("Nobody", "docs"), folder.0.join("two.zip")] {
        run(&view, Command::Go(Place::Folder(place)), cx);
        assert_eq!(on_disk(cx), None);
        cx.run_until_parked();
        assert_eq!(on_disk(cx), None);
        cx.simulate_keystrokes("ctrl-l");
        cx.simulate_input("cmd");
        cx.run_until_parked();
        assert!(!shown(&view, cx).contains(&"cmd".to_owned()));
        cx.simulate_keystrokes("escape");
    }
}
