use backend_core::settings::Settings;
use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use gpui_component::Root;

use super::*;
use crate::{
    app::{
        Run,
        updates::tests::{found, install, show},
    },
    ui::theme,
};

fn labels(step: &UpdateStep) -> Vec<&'static str> {
    buttons(step).into_iter().map(|(label, _)| label).collect()
}

#[test]
fn every_step_has_words_and_a_way_on() {
    let update = found;
    let steps = [
        (UpdateStep::Quiet, vec!["updates.look"]),
        (UpdateStep::Looking, vec!["updates.stop"]),
        (UpdateStep::Newest, vec!["updates.look"]),
        (UpdateStep::Known(update(UpdateState::Found)), vec!["updates.page", "updates.fetch"]),
        (UpdateStep::Known(update(UpdateState::Fetched)), vec!["updates.page", "updates.install"]),
        // From the zip: it cannot replace itself, so it does not say so.
        (UpdateStep::Known(update(UpdateState::OnItsPage)), vec!["updates.page"]),
        (UpdateStep::Fetching(update(UpdateState::Found), 5 << 20), vec!["updates.stop"]),
        (UpdateStep::Waiting(update(UpdateState::Fetched)), vec!["updates.stop"]),
        (UpdateStep::Failed("cut_off", Some(update(UpdateState::Found))), vec!["updates.page", "updates.fetch"]),
        (UpdateStep::Failed("offline", None), vec!["updates.look"]),
    ];
    for (step, expected) in steps {
        assert_eq!(labels(&step), expected, "{step:?}");
        let (said, is_wrong) = words(&step);
        assert!(!said.contains("updates.") && !said.contains("{}"), "{said}");
        assert_eq!(said.is_empty(), step == UpdateStep::Quiet);
        assert_eq!(is_wrong, matches!(step, UpdateStep::Failed(..)));
        assert!(labels(&step).into_iter().all(|label| t(label) != label));
    }
    assert_eq!(words(&UpdateStep::Fetching(update(UpdateState::Found), 5 << 20)).0, "5.0 MB of 20 MB");
    for code in ["offline", "no_release", "not_signed", "cut_off", "disk_full", "plugin_missing", "anything"] {
        assert_ne!(t(trouble(code)), trouble(code));
    }
}

#[gpui::test]
fn the_page_shows_it_only_when_updates_are_possible(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        install("page", cx);
        theme::apply(&Settings::default(), cx);
    });
    let run: Run = std::rc::Rc::new(|_, _, _| ());
    let (_, cx) = cx.add_window_view(|window, cx| {
        let page = cx.new(|cx| {
            let mut page = SettingsView::new(run, window, cx);
            page.wanted = "version".into();
            page
        });
        Root::new(page, window, cx)
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.simulate_resize(size(px(1020.), px(730.)));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    };
    draw(cx);
    assert!(cx.debug_bounds("updates.look").is_some());
    assert!(cx.debug_bounds("switch-Look for a newer version once a day").is_some());
    cx.update(|_, cx| show(UpdateStep::Known(found(UpdateState::Fetched)), cx));
    draw(cx);
    assert!(cx.debug_bounds("updates.install").is_some() && cx.debug_bounds("update-said").is_some());

    let switch = cx.debug_bounds("switch-Look for a newer version once a day").unwrap();
    cx.simulate_click(switch.center() + point(px(0.), px(0.)), Modifiers::default());
    assert!(cx.update(|_, cx| Backend::engine(cx).settings.read(|settings| settings.look_for_updates)));

    // Without a key there is no button and no switch.
    cx.update(|_, cx| {
        let data = std::env::temp_dir().join(format!("updates-view-none-{}", std::process::id()));
        Backend::install(backend_engine::Engine::new(&data), cx);
    });
    draw(cx);
    let is_possible = cx.update(|_, cx| Backend::engine(cx).updates.are_possible());
    assert_eq!(cx.debug_bounds("updates.install").is_some(), is_possible);
}
