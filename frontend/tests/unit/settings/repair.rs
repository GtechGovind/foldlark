use backend_core::settings::Settings;
use gpui::{Context, IntoElement, Render, Styled, TestAppContext, VisualTestContext, div, px, size};
use gpui_component::Root;

use super::*;
use crate::ui::theme;

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

/// The answers would change the registry, so no test presses them.
#[gpui::test]
fn both_ways_out_are_offered_and_it_can_wait(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        theme::apply(&Settings::default(), cx);
        // Without a window nothing is asked, and nothing breaks.
        ask_if_broken(Takeover::Broken, cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(gpui::AppContext::new(cx, |_| Empty), window, cx));
    let draw = |cx: &mut VisualTestContext| {
        cx.simulate_resize(size(px(900.), px(700.)));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    };
    cx.update(ask);
    draw(cx);
    let (back, repair) = ("settings.takeover.back", "settings.takeover.repair");
    assert!(cx.debug_bounds(back).unwrap().right() <= cx.debug_bounds(repair).unwrap().left());
    cx.simulate_keystrokes("escape");
    draw(cx);
    cx.update(|window, cx| assert!(!window.has_active_dialog(cx), "it can wait until the next start"));
}
