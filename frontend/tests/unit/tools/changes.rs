use std::{cell::RefCell, path::PathBuf, rc::Rc};

use backend_core::settings::Settings;
use backend_engine::Engine;
use gpui::{AppContext, Modifiers, MouseButton, TestAppContext, point, px as pixels, size};
use gpui_component::Root;

use super::*;
use crate::ui::theme;

fn changed(what: What, path: &str, old: Option<&str>, unwatched: bool) -> Changed {
    let path = PathBuf::from(path);
    let note = backend_engine::sizes::Note {
        what,
        path: path.strip_prefix("C:\\").unwrap().into(),
        old: old.map(Into::into),
        is_folder: false,
        when: 1_700_000_000,
        unwatched,
    };
    Changed { note, path }
}

#[test]
fn a_time_starts_at_midnight_on_the_users_clock() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(20 * DAY + 3600);
    let days = |back, offset| since(back, now, offset).duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(days(Back::Today, 0), 20 * DAY);
    assert_eq!(days(Back::Week, 0), 14 * DAY);
    // Two hours west of Greenwich it is still the day before.
    assert_eq!(days(Back::Today, -7200), 19 * DAY + 7200);
    assert_eq!(days(Back::All, 0), 0);
}

#[gpui::test]
fn a_click_shows_what_is_there_and_nothing_for_what_is_gone(cx: &mut TestAppContext) {
    let data = crate::free_folder::free_folder("frontend-changes");
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        Backend::install(Engine::new(&data), cx);
        theme::apply(&Settings::default(), cx);
    });
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let run: Run = Rc::new(move |command, _, _| seen.borrow_mut().push(command));
    let mut made = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| ChangesView::new(run, cx));
        made = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = made.unwrap();
    cx.simulate_resize(size(pixels(900.), pixels(600.)));
    // Without the index the page says how to get one.
    let started = std::time::Instant::now();
    while view.read_with(cx, |view, _| matches!(view.list, List::Waiting)) {
        assert!(started.elapsed() < Duration::from_secs(10));
        cx.run_until_parked();
    }
    assert_eq!(view.read_with(cx, |view, _| view.state()), (Some(t("tools.changes.off").to_owned()), None));

    view.update(cx, |view, cx| {
        view.reading = Task::ready(());
        view.list = List::Ready(Changes {
            list: vec![
                changed(What::Renamed, "C:\\Work\\new.txt", Some("Work\\old.txt"), false),
                changed(What::Deleted, "C:\\Work\\gone.txt", None, true),
            ],
            has_more: true,
            since: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1)),
        });
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |view, _| view.state()).0.is_some_and(|says| says.ends_with("Only the newest 2 are shown"))
    );
    for row in ["changed-0", "changed-1"] {
        let at = cx.debug_bounds(row).unwrap().origin + point(pixels(60.), pixels(20.));
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }
    let asked = asked.borrow();
    assert!(matches!(asked.as_slice(), [Command::Reveal(path)] if path == std::path::Path::new("C:\\Work\\new.txt")));
}
