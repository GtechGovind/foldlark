//! What waits for the first frame. The copy here is a private one, which changes nothing in Windows.

use backend_core::navigation::Place;
use backend_engine::{Engine, private::PrivateFolder};
use gpui::TestAppContext;

use super::*;

#[gpui::test]
fn the_index_and_all_else_start_only_after_the_first_frame(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let temp = crate::free_folder::free_folder("start");
    let folder = PrivateFolder::new(&temp).unwrap();
    let data = folder.path.join("data");
    std::fs::create_dir(&data).unwrap();
    let engine = Engine::private(&data, &folder).unwrap();
    assert!(engine.is_private && !engine.settings.read(|settings| settings.index));
    engine.settings.try_out(|settings| settings.welcomed = true);
    cx.update(|cx| {
        gpui_component::init(cx);
        Backend::install(engine, cx);
        crate::app::apply_look(cx);
        cx.set_global(LaterStarts(None));
        window::open(Place::Home, Job::start(events::APP_WINDOW), cx).detach();
        assert!(!cx.has_global::<Working>(), "there is no window yet");
    });
    while cx.windows().is_empty() {
        assert!(cx.executor().tick(), "the window never came");
    }
    assert!(!cx.read(|cx| cx.has_global::<Working>()), "the window is not on the screen yet");
    cx.run_until_parked();
    // Drawing it is not enough either: only the screen's next picture shows that it is there. Tests have no screen.
    assert!(!cx.read(|cx| cx.has_global::<Working>()));
    cx.update(|cx| {
        after_first_frame(cx);
        assert!(cx.has_global::<Working>() && !cx.has_global::<LaterStarts>());
        assert!(!cx.global::<Working>().checks_takeover);
        // A second window starts nothing again.
        after_first_frame(cx);
        for window in cx.windows() {
            window.update(cx, |_, window, _| window.remove_window()).unwrap();
        }
    });
    cx.run_until_parked();
    cx.update(|cx| drop(cx.remove_global::<Backend>()));
    cx.run_until_parked();
}
