//! What reaches the window from outside: a second start and an edited settings file.

use std::path::{Path, PathBuf};

use backend_core::{
    actions::ActionId,
    logs::{Job, events},
    navigation::Place,
    settings::{OpensIn, WindowPlace},
};
use backend_engine::instance::Where;
use gpui::{TestAppContext, VisualTestContext, point, px, size};
use gpui_component::WindowExt;

use super::{
    from_outside::{can_run_from_outside, open_from_outside, run_from_outside},
    opening::tell,
    remember,
    tests::{messages, place, run, start, until, windows},
};
use crate::{
    app::{Backend, Command, follow_settings},
    ui::theme::colors,
};

fn open(folder: PathBuf, item: Option<PathBuf>, place: Option<Where>, cx: &mut gpui::App) {
    open_from_outside(folder, item, place, Job::start(events::APP_WINDOW), cx);
}

fn folder_of(item: &Path) -> PathBuf {
    item.parent().unwrap().to_owned()
}

#[gpui::test]
fn a_later_start_opens_its_folder_in_a_new_tab_here(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let one = folder.make("one");
    std::fs::write(one.join("file.txt"), "test").unwrap();
    cx.update(|_, cx| {
        cx.defer({
            let one = one.clone();
            move |cx| open(one, None, None, cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Place::Folder(one.clone()));
    assert_eq!(view.read_with(cx, |view, _| view.tabs.all().len()), 2);
    assert_eq!(windows(cx).len(), 1);
    // A folder that is not there leads to Home, and the user hears why.
    let gone = folder.0.join("gone");
    cx.update(|_, cx| cx.defer(move |cx| open(gone, None, None, cx)));
    until(cx, |cx| place(&view, cx) == Place::Home);
    assert_eq!(messages(cx), 1);
    // A file is shown in its folder.
    let file = one.join("file.txt");
    cx.update(|_, cx| cx.defer(move |cx| open(file, None, None, cx)));
    until(cx, |cx| place(&view, cx) == Place::Folder(one.clone()));
    // What another program wants to point at is selected.
    let file = one.join("file.txt");
    cx.update(|_, cx| cx.defer(move |cx| open(folder_of(&file), Some(file), None, cx)));
    until(cx, |cx| view.read_with(cx, |view, cx| view.active_pane().unwrap().facts(cx).selected == 1));
}

#[gpui::test]
fn an_edited_settings_file_counts_at_once(cx: &mut TestAppContext) {
    let (folder, _view, cx) = start(cx, |_| Place::Home);
    let _following = cx.update(|_, cx| follow_settings(cx));
    assert!(cx.update(|_, cx| !colors(cx).dark));
    let file = folder.0.join(r"data\settings.json");
    std::fs::write(&file, r#"{"theme": "dark"}"#).unwrap();
    until(cx, |cx| cx.update(|_, cx| colors(cx).dark));
    std::fs::write(&file, "{ not json").unwrap();
    until(cx, |cx| messages(cx) == 1);
    assert!(cx.update(|_, cx| colors(cx).dark));
}

#[gpui::test]
fn a_new_window_opens_where_the_last_one_was(cx: &mut TestAppContext) {
    let (_folder, view, cx) = start(cx, |_| Place::Home);
    cx.simulate_resize(size(px(900.), px(600.)));
    let last = cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.window)).unwrap();
    assert_eq!((last.width, last.height), (900, 600));
    // The first window is still there, so the second one does not cover it.
    run(&view, Command::Action(ActionId::NewWindow), cx);
    let (bounds, _) = cx.update(|_, cx| remember::place(None, cx)).unwrap();
    assert_eq!(bounds.get_bounds().origin, point(px(last.left as f32 + 32.), px(last.top as f32 + 32.)));
    assert_eq!(bounds.get_bounds().size, size(px(900.), px(600.)));
    // On a monitor that is gone, Windows chooses the place.
    cx.update(|_, cx| {
        Backend::engine(cx).settings.try_out(|settings| settings.window = Some(WindowPlace { left: 90_000, ..last }));
        assert!(remember::place(None, cx).is_none());
    });
}

#[gpui::test]
fn the_same_message_shows_once(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(cx, |_| Place::Home);
    for key in ["window.busy", "window.busy", "window.same_folder"] {
        cx.update(|_, cx| cx.defer(move |cx| tell(key, cx)));
        cx.run_until_parked();
    }
    assert_eq!(messages(cx), 2);
}

#[gpui::test]
fn folders_open_here_and_more_of_them_in_tabs(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let (one, two) = (folder.make("one"), folder.make("two"));
    super::tests::run(&view, Command::Open(vec![one.clone(), two]), cx);
    until(cx, |cx| place(&view, cx) == Place::Folder(one.clone()));
    assert_eq!(view.read_with(cx, |view, _| view.tabs.all().len()), 2);
    // Something that is gone says so. No app is started for it.
    super::tests::run(&view, Command::Open(vec![folder.0.join("gone.txt")]), cx);
    until(cx, |cx| messages(cx) == 1);
}

#[gpui::test]
fn the_first_frame_ends_the_start_job(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(cx, |_| Place::Home);
    cx.update(|_, cx| cx.defer(|cx| super::open(Place::Home, Job::start(events::APP_WINDOW), cx).detach()));
    cx.run_until_parked();
    let all = windows(cx);
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|(_, view)| view.read_with(cx, |view, _| view.start.is_none())));
}

/// Outside of any window, as when a later start asks.
fn outside<T: 'static>(cx: &mut VisualTestContext, work: impl FnOnce(&mut gpui::App) -> T + 'static) -> T {
    let result = std::rc::Rc::new(std::cell::RefCell::new(None));
    let to = result.clone();
    cx.update(|_, cx| cx.defer(move |cx| *to.borrow_mut() = Some(work(cx))));
    cx.run_until_parked();
    result.take().unwrap()
}

#[gpui::test]
fn a_command_chooses_the_tab_the_window_or_the_other_side(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let [one, two, three, four] = ["one", "two", "three", "four"].map(|name| folder.make(name));
    let sides = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| (view.tabs.all().len(), view.active_panes().unwrap().is_split()))
    };
    // The user wants windows, but this one asks for a tab.
    outside(cx, |cx| Backend::engine(cx).settings.try_out(|settings| settings.from_outside = OpensIn::Window));
    outside(cx, {
        let one = one.clone();
        move |cx| open(one, None, Some(Where::Tab), cx)
    });
    assert_eq!((place(&view, cx), sides(cx)), (Place::Folder(one.clone()), (2, false)));
    outside(cx, {
        let two = two.clone();
        move |cx| open(two, None, Some(Where::OtherPane), cx)
    });
    assert_eq!((place(&view, cx), sides(cx)), (Place::Folder(two), (2, true)));
    // Already split: the side without the keyboard shows it.
    outside(cx, {
        let three = three.clone();
        move |cx| open(three, None, Some(Where::OtherPane), cx)
    });
    assert_eq!((place(&view, cx), sides(cx)), (Place::Folder(three), (2, true)));
    assert_eq!(windows(cx).len(), 1);
    // Until the new window is there, an action would run in the old one.
    let item = four.join("item.txt");
    std::fs::write(&item, "1").unwrap();
    let shown = item.clone();
    let can_run = outside(cx, move |cx| {
        open(four, Some(shown), Some(Where::Window), cx);
        can_run_from_outside(ActionId::GoHome, None, cx)
    });
    assert_eq!(can_run, Err("loading"));
    assert_eq!(windows(cx).len(), 2);
    let own = view.entity_id();
    let (_, new) = windows(cx).into_iter().find(|(_, view)| view.entity_id() != own).unwrap();
    until(cx, |cx| new.update(cx, |new, cx| new.selected(cx)) == [item.clone()]);
}

#[gpui::test]
fn a_command_runs_an_action_only_when_the_shortcut_could(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |folder| Place::Folder(folder.make("one")));
    let one = folder.0.join("one");
    let (first, second) = (one.join("First.txt"), one.join("second.txt"));
    std::fs::write(&first, "1").unwrap();
    std::fs::write(&second, "2").unwrap();
    let selected = |cx: &mut VisualTestContext| view.update(cx, |view, cx| view.selected(cx));
    let can = |action, on: Option<&Path>, cx: &mut VisualTestContext| {
        let on = on.map(Path::to_owned);
        outside(cx, move |cx| can_run_from_outside(action, on.as_deref(), cx))
    };
    until(cx, |cx| can(ActionId::Delete, None, cx) == Err("nothing_selected"));
    // Capital letters make no difference, as everywhere in Windows.
    outside(cx, {
        let item = one.join("FIRST.TXT");
        move |cx| open(folder_of(&item), Some(item), None, cx)
    });
    until(cx, |cx| selected(cx) == [first.clone()]);
    assert_eq!(can(ActionId::DeleteForever, None, cx), Ok(()));
    assert_eq!(can(ActionId::DeleteForever, Some(&one.join("first.txt")), cx), Ok(()));
    // The user selected something else meanwhile.
    assert_eq!(can(ActionId::DeleteForever, Some(&second), cx), Err("not_selected"));
    // One item on each side. The third time, the first side is back.
    for item in [&first, &second] {
        let shown = item.clone();
        outside(cx, move |cx| open(folder_of(&shown), Some(shown), Some(Where::OtherPane), cx));
        until(cx, |cx| selected(cx) == [item.clone()]);
    }
    // An item that is not there leaves nothing selected, so that no other one is deleted.
    let gone = one.join("gone.txt");
    outside(cx, move |cx| open(folder_of(&gone), Some(gone), Some(Where::OtherPane), cx));
    until(cx, |cx| can(ActionId::DeleteForever, None, cx) != Err("loading"));
    assert_eq!(can(ActionId::DeleteForever, None, cx), Err("nothing_selected"));

    let item = second.clone();
    outside(cx, move |cx| open(folder_of(&item), Some(item), None, cx));
    until(cx, |cx| selected(cx) == [second.clone()]);
    outside(cx, |cx| run_from_outside(ActionId::DeleteForever, cx));
    until(cx, |cx| cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(second.exists(), "it asks first, as in the app");
    // Nothing else runs until the question is answered.
    assert_eq!(can(ActionId::SelectAll, None, cx), Err("question_open"));
    cx.simulate_keystrokes("escape");
    until(cx, |cx| can(ActionId::SelectAll, None, cx).is_ok());
    assert!(second.exists());
}

#[gpui::test]
fn without_a_window_no_action_runs(cx: &mut TestAppContext) {
    let result = cx.update(|cx| can_run_from_outside(ActionId::GoHome, None, cx));
    assert_eq!(result, Err("no_window"));
}

#[gpui::test]
fn the_first_window_opens_on_the_screen_in_use(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(cx, |_| Place::Home);
    cx.update(|_, cx| {
        let display = cx.displays().remove(0);
        let last = WindowPlace { left: 90_000, top: 0, width: 800, height: 600, maximized: false };
        Backend::engine(cx).settings.try_out(|settings| settings.window = Some(last));
        let corner = remember::corner_on(display.id().into(), cx).unwrap();
        assert!(display.bounds().contains(&corner));
        // A screen that is gone since.
        assert_eq!(remember::corner_on(12_345, cx), None);
        Backend::engine(cx).settings.try_out(|settings| settings.window = Some(WindowPlace { left: 0, ..last }));
        assert_eq!(remember::corner_on(display.id().into(), cx), None, "it opens there anyway");
    });
}

#[gpui::test]
fn only_a_private_window_says_that_it_is_one(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(cx, |_| Place::Home);
    let is_marked = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.debug_bounds("private").is_some()
    };
    assert!(!is_marked(cx));
    cx.update(|_, cx| {
        let mut engine = Backend::engine(cx);
        engine.is_private = true;
        Backend::install(engine, cx);
    });
    assert!(is_marked(cx));
}
