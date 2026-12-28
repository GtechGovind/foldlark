use backend_engine::Engine;
use gpui::TestAppContext;

use super::*;

#[gpui::test]
fn the_helper_runs_only_when_wanted_and_only_for_one_copy(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("dialogs-test-{}", std::process::id()));
    cx.executor().allow_parking();
    cx.update(|cx| {
        Backend::install(Engine::new(&folder), cx);
        let runs = |cx: &mut App| {
            follow(cx);
            cx.default_global::<Dialogs>().job.is_some()
        };
        assert!(!runs(cx));
        Backend::engine(cx).settings.try_out(|settings| settings.dialog_folders = true);
        assert!(!runs(cx), "another copy does it");
        background::set_reachable(true, cx);
        assert!(runs(cx));
        Backend::engine(cx).settings.try_out(|settings| settings.dialog_folders = false);
        assert!(!runs(cx));
    });
}
