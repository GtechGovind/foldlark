//! Life without a window: when the app stays, rests, gives memory back and wakes.

use std::path::PathBuf;

use backend_engine::Engine;
use gpui::TestAppContext;

use super::*;

/// An app without a window. Its data is in a folder of its own.
fn app(name: &str, cx: &mut TestAppContext) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("background-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    cx.executor().allow_parking();
    cx.update(|cx| Backend::install(Engine::new(&folder), cx));
    folder
}

fn end(folder: PathBuf, cx: &mut TestAppContext) {
    cx.update(|cx| {
        *cx.default_global::<Background>() = Background::default();
        drop(cx.remove_global::<Backend>());
    });
    cx.run_until_parked();
    let _ = std::fs::remove_dir_all(folder);
}

fn rests(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| cx.default_global::<Background>().rest.is_some())
}

/// Whether everything of the rest is done, so that nothing wakes the app any more.
fn is_quiet(cx: &mut TestAppContext) -> bool {
    cx.run_until_parked();
    cx.update(|cx| cx.default_global::<Background>().rest.as_ref().unwrap().is_ready())
}

#[gpui::test]
fn it_stays_only_when_the_user_wants_it_and_a_later_start_can_reach_it(cx: &mut TestAppContext) {
    let folder = app("stay", cx);
    for (keep_running, reachable) in [(true, true), (true, false), (false, true), (false, false)] {
        cx.update(|cx| {
            *cx.default_global::<Background>() = Background { reachable, ..Background::default() };
            Backend::engine(cx).settings.try_out(move |settings| settings.keep_running = keep_running);
            window_closed(cx);
        });
        assert_eq!(rests(cx), keep_running && reachable, "wanted {keep_running}, reachable {reachable}");
    }
    end(folder, cx);
}

#[gpui::test]
fn a_window_that_is_left_keeps_the_app_awake(cx: &mut TestAppContext) {
    let folder = app("left", cx);
    cx.add_empty_window();
    let window = cx.windows()[0];
    cx.update(|cx| set_reachable(true, cx));
    cx.update(window_closed);
    assert!(!rests(cx));
    cx.update_window(window, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    cx.update(window_closed);
    assert!(rests(cx));
    end(folder, cx);
}

#[gpui::test]
fn it_gives_memory_back_three_times_and_then_nothing_runs(cx: &mut TestAppContext) {
    let folder = app("trim", cx);
    cx.update(|cx| {
        follow(cx);
        assert!(cx.default_global::<Background>().settings.is_some());
        rest(cx);
        assert!(cx.default_global::<Background>().settings.is_none(), "nobody sees an edit of the settings");
    });
    for wait in [REST_AFTER].into_iter().chain(TRIM_AFTER) {
        assert!(!is_quiet(cx));
        cx.executor().advance_clock(wait);
    }
    assert!(is_quiet(cx));
    end(folder, cx);
}

#[gpui::test]
fn a_window_that_opens_soon_stops_the_rest(cx: &mut TestAppContext) {
    let folder = app("wake", cx);
    cx.update(rest);
    cx.executor().advance_clock(REST_AFTER / 2);
    cx.update(wake);
    assert!(!rests(cx));
    // Waking twice, or without a rest, is fine.
    cx.update(wake);
    end(folder, cx);
}
