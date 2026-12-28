use std::{cell::Cell, rc::Rc};

use backend_core::settings::{Manifest, Want};
use gpui::{App, TestAppContext, Window};

use super::Test;
use crate::{app::Command, settings::extensions::ask, ui::text::t};

fn manifest(wants: &[&str]) -> Manifest {
    let text = serde_json::json!({
        "interface": 1, "id": "test.lines", "name": "Line count", "version": "1.2", "program": "lines.exe",
        "wants": wants, "actions": [{"id": "count", "name": "Count"}],
    });
    Manifest::read(text.to_string().as_bytes()).unwrap()
}

fn is_on(settings: &backend_core::settings::Settings) -> bool {
    settings.extensions_on().count() == 1
}

#[gpui::test]
fn an_add_on_is_switched_off_and_removed_in_one_click(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.view.update(test.cx, |view, cx| view.change(|settings| settings.add_extension(manifest(&["names"])), cx));
    test.open("settings.extensions");
    test.until("it is saved", is_on);
    test.click("switch-Use Line count");
    test.until("it is off", |settings| settings.extensions[0].is_off);
    test.click("switch-Use Line count");
    test.until("it is on again", is_on);
    test.click("settings.extensions.remove");
    test.until("it is gone", |settings| settings.extensions.is_empty());
    assert!(matches!(test.asked.borrow()[..], [Command::Tell("settings.extensions.removed")]));
    assert!(test.sees("switch-Use Line count").is_none());
}

#[gpui::test]
fn a_reset_of_the_settings_keeps_add_ons(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    test.view.update(test.cx, |view, cx| {
        view.change(|settings| settings.add_extension(manifest(&[])), cx);
        view.reset(cx);
    });
    test.until("it is saved", is_on);
}

#[gpui::test]
fn nothing_is_installed_without_a_clear_yes(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let count = Rc::new(Cell::new(0));
    let open = |test: &mut Test, is_update| {
        let installed = count.clone();
        let yes = Rc::new(move |_: &mut Window, _: &mut App| installed.set(installed.get() + 1));
        test.cx.update(|window, cx| ask(&manifest(&["read"]), vec![Want::Read], is_update, yes, window, cx));
        test.draw();
    };
    // Enter presses the button with the focus, and that is the safe one.
    for key in ["enter", "escape"] {
        open(&mut test, false);
        assert!(test.sees("extension-yes").is_some());
        test.press(key);
        assert!(test.sees("extension-yes").is_none(), "{key}");
    }
    open(&mut test, true);
    test.click("extension-no");
    assert_eq!(count.get(), 0);
    open(&mut test, true);
    test.click("extension-yes");
    assert_eq!(count.get(), 1);
    assert!(test.sees("extension-yes").is_none());
}

#[gpui::test]
fn a_file_that_is_no_add_on_is_refused_in_words(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.folder.0.join("notes.txt");
    std::fs::write(&file, "x").unwrap();
    test.view.update_in(test.cx, |view, window, cx| view.check_extension(file, window, cx));
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while test.sees("extension-close").is_none() {
        assert!(std::time::Instant::now() < limit);
        std::thread::sleep(std::time::Duration::from_millis(5));
        test.draw();
    }
    test.press("escape");
    assert!(test.sees("extension-close").is_none());
}

#[test]
fn every_text_of_the_page_is_there() {
    let codes = ["none", "unreadable", "too_new", "unsafe", "too_large", "no_program"];
    let problems = codes.map(|code| format!("settings.extensions.problem.{code}"));
    let more = ["", ".more", ".more.why", ".ask", ".ask.why", ".yes", ".no", ".done", ".removed", ".problem"];
    let more = more.map(|end| format!("settings.extensions{end}"));
    for key in problems.into_iter().chain(more) {
        let key: &'static str = Box::leak(key.into_boxed_str());
        assert_ne!(t(key), key);
    }
}
