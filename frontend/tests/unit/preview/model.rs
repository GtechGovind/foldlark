use gpui::px;
use gpui::{Entity, Modifiers, TestAppContext, point};

use super::*;
use crate::preview::{
    Preview,
    content::Content,
    pages::tests::samples,
    tests::{TestFolder, open_window, show, use_viewer, wait},
};

fn view(preview: &Preview) -> Option<Entity<ModelView>> {
    if let Content::Model(view) = &preview.shown.as_ref()?.content { Some(view.clone()) } else { None }
}

/// The newest view is on the screen with all its points.
fn is_ready(preview: &Preview, cx: &gpui::App) -> bool {
    view(preview).is_some_and(|view| {
        let view = view.read(cx);
        view.drawing.is_none() && view.shown.is_some_and(|(shown, (width, _))| shown == view.view && width == 2000)
    })
}

#[gpui::test]
fn a_model_turns_with_the_mouse_and_keys(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (preview, _, cx) = open_window(&folder, cx);
    use_viewer(&preview, cx);
    cx.simulate_resize(gpui::size(px(1300.), px(900.)));
    show(&preview, &folder.file("a.stl", samples::stl()), cx);
    wait(&preview, cx, is_ready);
    let view = preview.read_with(cx, |preview, _| view(preview).unwrap());
    let middle = cx.debug_bounds("preview-model").unwrap().center();
    let button = MouseButton::Left;
    cx.simulate_mouse_down(middle, button, Modifiers::default());
    // The model follows the hand: to the right, and its top towards the user.
    cx.simulate_mouse_move(middle + point(px(50.), px(20.)), button, Modifiers::default());
    let turned = view.read_with(cx, |view, _| view.view);
    assert!(turned.around < FIRST_VIEW.around && turned.above > FIRST_VIEW.above, "{turned:?}");
    // Also outside the panel.
    cx.simulate_mouse_move(point(px(1.), px(1.)), button, Modifiers::default());
    cx.simulate_mouse_up(point(px(1.), px(1.)), button, Modifiers::default());
    let turned = view.read_with(cx, |view, _| view.view);
    assert_eq!(turned.above, -FRAC_PI_2);
    cx.simulate_mouse_move(middle, MouseButton::Left, Modifiers::default());
    assert_eq!(view.read_with(cx, |view, _| view.view), turned);
    wait(&preview, cx, is_ready);

    for _ in 0..40 {
        cx.simulate_keystrokes("up + shift-left");
    }
    view.read_with(cx, |view, _| assert_eq!((view.view.above, view.percent()), (FRAC_PI_2, 1600)));
    cx.simulate_keystrokes("0");
    wait(&preview, cx, is_ready);
    assert_eq!(view.read_with(cx, |view, _| view.view), FIRST_VIEW);
}

#[gpui::test]
fn icons_show_every_size(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (preview, _, cx) = open_window(&folder, cx);
    use_viewer(&preview, cx);
    show(&preview, &folder.file("a.ico", samples::icon(&[16, 32, 48])), cx);
    wait(
        &preview,
        cx,
        |preview, cx| matches!(&preview.shown.as_ref().unwrap().content, Content::Sizes(view) if view.read(cx).count() == 3),
    );
    cx.run_until_parked();
    assert!(cx.debug_bounds("preview-sizes").is_some());
}
