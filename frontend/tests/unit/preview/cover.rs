use std::{fs, path::PathBuf, thread, time::Instant};

use backend_engine::Engine;
use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::ui::theme;

/// Waits for the engine, which works on its own threads.
fn wait(cx: &mut VisualTestContext, view: &gpui::Entity<Cover>, done: impl Fn(&Inside) -> bool) {
    let started = Instant::now();
    while !view.read_with(cx, |view, _| done(&view.inside)) {
        assert!(started.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn it_shows_the_first_lines_and_reads_only_what_is_new(cx: &mut TestAppContext) {
    let folder: PathBuf = std::env::temp_dir().join(format!("cover-test-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let (text, other) = (folder.join("a.txt"), folder.join("b.bin"));
    fs::write(&text, "one\ntwo").unwrap();
    fs::write(&other, [0, 1, 2, 0]).unwrap();
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::apply(&Default::default(), cx);
        Backend::install(Engine::new(&folder), cx);
    });
    cx.executor().allow_parking();
    let (view, cx) = cx.add_window_view(|_, cx| Cover::new(14., cx));

    view.update(cx, |view, cx| view.show(&text, ItemKind::File, None, cx));
    wait(cx, &view, |inside| matches!(inside, Inside::Text(rows) if rows.len() == 2 && rows[0] == "one"));
    // The same once more keeps what is there.
    view.update(cx, |view, cx| {
        view.show(&text, ItemKind::File, None, cx);
        assert!(matches!(view.inside, Inside::Text(_)));
        view.show(&other, ItemKind::File, None, cx);
        assert!(matches!(view.inside, Inside::Reading));
    });
    wait(cx, &view, |inside| matches!(inside, Inside::Icon));

    cx.update(|_, cx| Backend::install(Engine::new(&folder), cx));
    let _ = fs::remove_dir_all(&folder);
}
