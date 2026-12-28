//! With a key made of nothing and no plugin beside the test, so nobody is ever asked.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use backend_engine::{
    Engine,
    updates::{UpdateKey, Updates as Engines},
};
use gpui::TestAppContext;

use super::*;

/// The folder stays as long as the app of the test.
struct Kept(#[expect(dead_code, reason = "only kept until then")] crate::free_folder::FreeFolder);

impl Global for Kept {}

pub fn install(name: &str, cx: &mut App) -> PathBuf {
    let folder = crate::free_folder::free_folder(&format!("updates-{name}"));
    let data = folder.to_path_buf();
    let mut engine = Engine::new(&data);
    engine.updates = Engines::with(&data, None, UpdateKey::read(&"a".repeat(128)), "0.1.0", || true);
    Backend::install(engine, cx);
    cx.set_global(Kept(folder));
    data
}

pub fn found(state: UpdateState) -> Update {
    Update { version: "9.0.0".into(), bytes: 20 << 20, page: "https://example.org".into(), state }
}

pub fn show(step: UpdateStep, cx: &mut App) {
    set(step, cx);
}

fn until(cx: &mut TestAppContext, is_so: impl Fn(&UpdateStep) -> bool) {
    let limit = Instant::now() + Duration::from_secs(20);
    while !cx.update(|cx| is_so(&step(cx))) {
        assert!(Instant::now() < limit, "{:?}", cx.update(|cx| step(cx)));
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn trouble_is_shown_and_can_be_tried_again(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| _ = install("trouble", cx));
    cx.update(look);
    assert_eq!(cx.update(|cx| step(cx)), UpdateStep::Looking);
    until(cx, |step| *step == UpdateStep::Failed("plugin_missing", None));
    let update = found(UpdateState::Fetched);
    cx.update(|cx| fetch(update.clone(), cx));
    until(cx, |step| matches!(step, UpdateStep::Failed("nothing_new", Some(update)) if update.version == "9.0.0"));
    // What cannot be installed has to be fetched again.
    cx.update(|cx| install_now(update, cx));
    until(cx, |step| *step == UpdateStep::Failed("nothing_new", Some(found(UpdateState::Found))));
}

fn install_now(update: Update, cx: &mut App) {
    super::install(update, cx);
}

#[gpui::test]
fn stopping_keeps_what_was_found(cx: &mut TestAppContext) {
    cx.update(|cx| {
        install("stop", cx);
        let update = found(UpdateState::Found);
        for (now, then) in [
            (UpdateStep::Looking, UpdateStep::Quiet),
            (UpdateStep::Fetching(update.clone(), 5), UpdateStep::Known(update.clone())),
            (UpdateStep::Waiting(update.clone()), UpdateStep::Known(update)),
        ] {
            set(now, cx);
            stop(cx);
            assert_eq!(step(cx), then);
            assert!(cx.default_global::<Updates>().job.is_none());
        }
    });
}

#[gpui::test]
fn nothing_is_looked_for_until_the_user_wants_it(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let data = cx.update(|cx| install("off", cx));
    cx.update(window_opened);
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    cx.update(window_opened);
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| step(cx)), UpdateStep::Quiet);
    assert!(!data.join("updates").exists());
}
