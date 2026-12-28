use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    time::{Duration, UNIX_EPOCH},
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

type Asked = Rc<RefCell<Vec<Command>>>;

/// The list for `C:\no\letter.txt`, with only what the test says.
fn open(cx: &mut TestAppContext) -> (Entity<VersionsWindow>, Asked, &mut VisualTestContext) {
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
    let view = cx.update(|window, cx| show(r"C:\no\letter.txt".into(), run, window, cx));
    view.update(cx, |view, _| view.reader = Task::ready(()));
    (view, asked, cx)
}

fn heard(cx: &mut VisualTestContext) -> String {
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
}

fn found(view: &Entity<VersionsWindow>, found: Result<Vec<Version>, &'static str>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| {
        view.found = Some(found);
        cx.notify();
    });
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    heard(cx);
    let at = cx.debug_bounds(name).unwrap().center();
    cx.simulate_click(at, Modifiers::default());
}

fn version(is_folder: bool) -> Version {
    // 10:05 on the clock of this PC, wherever it is.
    let world = UNIX_EPOCH + Duration::from_secs(1_796_119_500);
    let kept = UNIX_EPOCH + Duration::from_secs(1_796_119_500_u64.strict_add_signed(-clock_offset_at(world)));
    Version { path: r"\\localhost\C$\@GMT\no\letter.txt".into(), kept, modified: Some(kept), is_folder, size: 2048 }
}

#[gpui::test]
fn it_says_when_there_is_nothing_or_a_problem(cx: &mut TestAppContext) {
    let (view, _, cx) = open(cx);
    assert!(heard(cx).contains("Searching"));
    found(&view, Ok(Vec::new()), cx);
    assert!(heard(cx).contains("Windows kept no older versions of this."));
    found(&view, Err("access_denied"), cx);
    assert!(heard(cx).contains(transfers::error("access_denied")));
    click("versions-close", cx);
    heard(cx);
    assert!(cx.debug_bounds("versions").is_none());
}

#[gpui::test]
fn an_older_file_comes_back_under_a_name_with_its_date(cx: &mut TestAppContext) {
    let (view, asked, cx) = open(cx);
    found(&view, Ok(vec![version(false)]), cx);
    let now = heard(cx);
    assert!(now.contains("1 Dec 2026, 10:05, 2"), "{now}");
    click("version-restore-0", cx);
    let asked = asked.borrow();
    let [Command::Work(FileWork::RestoreVersion { version: from, to })] = asked.as_slice() else { panic!("{asked:?}") };
    assert_eq!(*from, version(false).path);
    assert_eq!(to, Path::new(r"C:\no\letter (2026-12-01 10.05).txt"));
}

#[gpui::test]
fn older_folders_open_and_files_show_in_the_preview(cx: &mut TestAppContext) {
    let (view, asked, cx) = open(cx);
    found(&view, Ok(vec![version(false), version(true)]), cx);
    click("version-look-0", cx);
    assert!(matches!(asked.borrow_mut().pop(), Some(Command::Preview(_))));
    let run = view.read_with(cx, |view, _| view.run.clone());
    let view = cx.update(|window, cx| show(r"C:\no\letter".into(), run, window, cx));
    view.update(cx, |view, _| view.reader = Task::ready(()));
    found(&view, Ok(vec![version(true)]), cx);
    click("version-look-0", cx);
    assert!(matches!(asked.borrow_mut().pop(), Some(Command::GoInNewTab(Place::Folder(_)))));
}
