//! Never with the switches on that change Windows: this PC belongs to somebody.

use std::path::PathBuf;

use backend_engine::Engine;
use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext, size};
use gpui_component::Root;

use super::*;
use crate::ui::theme;

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

fn start<'a>(name: &str, cx: &'a mut TestAppContext) -> (PathBuf, &'a mut VisualTestContext) {
    let data = std::env::temp_dir().join(format!("first-run-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        Backend::install(Engine::new(&data), cx);
        theme::apply(&Settings::default(), cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let empty = cx.new(|_| Empty);
        Root::new(empty, window, cx)
    });
    cx.update(open);
    draw(cx);
    assert!(cx.debug_bounds("first-run-title").is_some());
    (data, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.simulate_resize(size(px(900.), px(700.)));
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there")).center();
    cx.simulate_click(at, Modifiers::default());
    draw(cx);
}

fn press(key: &'static str, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse(key).unwrap();
    let down = KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false };
    cx.simulate_event(down);
    cx.simulate_event(KeyUpEvent { keystroke });
    draw(cx);
}

fn now(cx: &mut VisualTestContext) -> Settings {
    cx.update(|_, cx| Backend::engine(cx).settings.read(Settings::clone))
}

#[gpui::test]
fn skipping_changes_nothing(cx: &mut TestAppContext) {
    let (_, cx) = start("skip", cx);
    click("settings.theme-settings.dark", cx);
    click("first-run-skip", cx);
    assert!(cx.debug_bounds("first-run-title").is_none());
    assert_eq!(now(cx), Settings::default());
}

#[gpui::test]
fn start_takes_over_what_was_chosen(cx: &mut TestAppContext) {
    let (_, cx) = start("start", cx);
    click("settings.theme-settings.dark", cx);
    assert_eq!(now(cx).theme, Theme::Automatic, "nothing counts before the end");
    // The main button has the focus, unless a click took it.
    click("first-run-start", cx);
    assert!(cx.debug_bounds("first-run-title").is_none());
    assert_eq!(now(cx), Settings { theme: Theme::Dark, ..Settings::default() });
}

#[gpui::test]
fn the_keyboard_is_enough(cx: &mut TestAppContext) {
    let (_, cx) = start("keys", cx);
    press("escape", cx);
    assert!(cx.debug_bounds("first-run-title").is_none());
    cx.update(open);
    draw(cx);
    press("enter", cx);
    assert!(cx.debug_bounds("first-run-title").is_none());
    assert_eq!(now(cx), Settings::default());
}

#[gpui::test]
fn an_app_in_a_folder_does_not_offer_to_change_windows(cx: &mut TestAppContext) {
    let (_, cx) = start("portable", cx);
    let labels = ["switch-Open folders with this app", "switch-Start with Windows"];
    assert!(labels.iter().all(|label| cx.debug_bounds(label).is_some()));
    cx.update(|_, cx| app::portable::install(false, cx));
    draw(cx);
    assert!(labels.iter().all(|label| cx.debug_bounds(label).is_none()));
    assert!(cx.debug_bounds("settings.theme-settings.dark").is_some());
}

#[gpui::test]
fn it_waits_for_a_window_and_shows_once(cx: &mut TestAppContext) {
    let (_, cx) = start("once", cx);
    click("first-run-skip", cx);
    // This test has no window of the app, so it is still to come.
    cx.update(|_, cx| show_first_run(cx));
    assert!(!now(cx).welcomed);
    cx.update(|_, cx| Backend::engine(cx).settings.try_out(|settings| settings.welcomed = true));
    cx.update(|_, cx| show_first_run(cx));
    draw(cx);
    assert!(cx.debug_bounds("first-run-title").is_none());
}
