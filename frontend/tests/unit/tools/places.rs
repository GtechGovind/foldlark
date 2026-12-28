use std::{cell::RefCell, path::Path, rc::Rc};

use backend_core::settings::Settings;
use backend_engine::Engine;
use gpui::{AppContext, Modifiers, TestAppContext, px as pixels, size};
use gpui_component::Root;

use super::*;
use crate::ui::theme;

#[gpui::test]
fn folders_open_here_and_the_rest_in_file_explorer(cx: &mut TestAppContext) {
    let data = std::env::temp_dir().join(format!("frontend-places-{}", std::process::id()));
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
        let view = cx.new(|cx| {
            let mut view = PlacesView::new(Tool::Libraries, run, cx);
            // Only the test decides what it shows.
            view.reading = Task::ready(());
            view
        });
        made = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = made.unwrap();
    cx.simulate_resize(size(pixels(900.), pixels(600.)));
    let item = |name: &str, path: Option<&str>| PlaceItem {
        name: name.into(),
        path: path.map(Into::into),
        address: format!("::{{{name}}}"),
    };
    view.update(cx, |view, cx| {
        // They arrive in any order and are shown by name.
        view.take(PlaceEvent::Items(vec![item("Sound", None)]), cx);
        view.take(PlaceEvent::Items(vec![item("Pictures", Some(r"C:\Pictures"))]), cx);
        view.take(PlaceEvent::Done, cx);
    });
    cx.run_until_parked();
    for row in ["place-0", "place-1"] {
        let at = cx.debug_bounds(row).unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    }
    let asked = asked.borrow();
    assert!(matches!(&asked[0], Command::Go(Place::Folder(folder)) if folder == Path::new(r"C:\Pictures")));
    assert!(matches!(&asked[1], Command::ShowInExplorer(place) if place == Path::new("::{Sound}")));
    // A place Windows cannot list still leads somewhere.
    view.update(cx, |view, cx| view.take(PlaceEvent::Failed("other"), cx));
    assert!(view.read_with(cx, |view, _| matches!(view.state, State::Failed("tools.places.failed"))));
    let _ = std::fs::remove_dir_all(&data);
}
