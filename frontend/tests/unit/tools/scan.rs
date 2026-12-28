use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use backend_engine::Engine;
use gpui::{IntoElement, Modifiers, Render, TestAppContext, VisualTestContext, px, size};
use gpui_component::Root;

use super::*;
use crate::ui;

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

/// A window whose scan says only what the test says.
fn open<'a>(items: &[&str], cx: &'a mut TestAppContext) -> (Entity<ScanWindow>, Asked, &'a mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        ui::theme::apply(&backend_core::settings::Settings::default(), cx);
        Backend::install(Engine::new(Path::new("")), cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let empty = cx.new(|_| Empty);
        Root::new(empty, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.simulate_accessibility_activation();
    let asked: Asked = Rc::default();
    let heard = asked.clone();
    let run: Run = Rc::new(move |command, _, _| heard.borrow_mut().push(command));
    let items = items.iter().map(PathBuf::from).collect();
    let view = cx.update(|window, cx| show(items, run, window, cx));
    view.update(cx, |view, _| view._reader = Task::ready(()));
    (view, asked, cx)
}

type Asked = Rc<RefCell<Vec<Command>>>;

fn heard(cx: &mut VisualTestContext) -> String {
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
}

fn say(view: &Entity<ScanWindow>, event: Scan, cx: &mut VisualTestContext) -> String {
    view.update(cx, |view, cx| {
        view.hear(event);
        cx.notify();
    });
    heard(cx)
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    heard(cx);
    let at = cx.debug_bounds(name).unwrap().center();
    cx.simulate_click(at, Modifiers::default());
}

#[gpui::test]
fn a_clean_file_is_called_clean(cx: &mut TestAppContext) {
    let (view, _, cx) = open(&[r"C:\no\a.txt"], cx);
    let first = heard(cx);
    assert!(first.contains("Checking") && first.contains("Stop"), "{first}");
    assert!(say(&view, Scan::Done, cx).contains("Nothing dangerous was found."));
    click("scan-close", cx);
    heard(cx);
    assert!(cx.debug_bounds("scan").is_none());
}

#[gpui::test]
fn danger_is_named_and_leads_to_windows_security(cx: &mut TestAppContext) {
    let (view, asked, cx) = open(&[r"C:\no\a.exe", r"C:\no\b.exe"], cx);
    say(&view, Scan::Unknown(r"C:\no\b.exe".into(), "not_found"), cx);
    say(&view, Scan::Dangerous(r"C:\no\a.exe".into()), cx);
    let last = say(&view, Scan::Done, cx);
    assert!(last.contains("These are dangerous") && last.contains("a.exe") && last.contains("b.exe. "), "{last}");
    assert!(!last.contains("Nothing dangerous"));
    click("scan-remove", cx);
    assert!(matches!(asked.borrow().as_slice(), [Command::OpenSettingsPage(REMOVE)]));
}

#[gpui::test]
fn nothing_good_is_said_without_an_answer(cx: &mut TestAppContext) {
    let (view, _, cx) = open(&[r"C:\no\a.exe"], cx);
    say(&view, Scan::Unknown(r"C:\no\a.exe".into(), "failed"), cx);
    let last = say(&view, Scan::Done, cx);
    assert!(last.contains("Some could not be checked.") && !last.contains("Nothing dangerous"));
    assert!(say(&view, Scan::Failed("no_antivirus"), cx).contains("Microsoft Defender is off"));
}
