//! What reaches the window from outside: a second start and an edited settings file.

use backend_core::{
    actions::ActionId,
    logs::{Job, events},
    navigation::Place,
    settings::WindowPlace,
};
use gpui::{TestAppContext, point, px, size};

use super::{
    opening::{open_from_outside, select_from_outside, tell},
    remember,
    tests::{messages, place, run, start, until, windows},
};
use crate::{
    app::{Backend, Command, follow_settings},
    ui::theme::colors,
};

#[gpui::test]
fn a_later_start_opens_its_folder_in_a_new_tab_here(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let one = folder.make("one");
    std::fs::write(one.join("file.txt"), "test").unwrap();
    cx.update(|_, cx| {
        cx.defer({
            let one = one.clone();
            move |cx| open_from_outside(one, cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(place(&view, cx), Place::Folder(one.clone()));
    assert_eq!(view.read_with(cx, |view, _| view.tabs.all().len()), 2);
    assert_eq!(windows(cx).len(), 1);
    // A folder that is not there leads to Home, and the user hears why.
    let gone = folder.0.join("gone");
    cx.update(|_, cx| cx.defer(move |cx| open_from_outside(gone, cx)));
    until(cx, |cx| place(&view, cx) == Place::Home);
    assert_eq!(messages(cx), 1);
    // A file is shown in its folder.
    let file = one.join("file.txt");
    cx.update(|_, cx| cx.defer(move |cx| open_from_outside(file, cx)));
    until(cx, |cx| place(&view, cx) == Place::Folder(one.clone()));
    // What another program wants to point at is selected.
    let file = one.join("file.txt");
    cx.update(|_, cx| cx.defer(move |cx| select_from_outside(&file, cx)));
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
    cx.update(|_, cx| cx.defer(|cx| super::open(Place::Home, Job::start(events::APP), cx)));
    cx.run_until_parked();
    let all = windows(cx);
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|(_, view)| view.read_with(cx, |view, _| view.start.is_none())));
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
        let engine = backend_engine::Engine { is_private: true, ..Backend::engine(cx) };
        Backend::install(engine, cx);
    });
    assert!(is_marked(cx));
}
