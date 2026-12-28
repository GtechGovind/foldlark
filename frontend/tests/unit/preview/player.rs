use gpui::{Entity, TestAppContext};

use super::*;
use crate::preview::{
    Preview,
    content::Content,
    pages::tests::samples,
    tests::{TestFolder, open_window, problem, show, use_viewer, wait},
};

fn view(preview: &Preview) -> Option<Entity<PlayerView>> {
    if let Content::Player(view) = &preview.shown.as_ref()?.content { Some(view.clone()) } else { None }
}

fn is(test: impl Fn(&PlayerView) -> bool) -> impl Fn(&Preview, &gpui::App) -> bool {
    move |preview, cx| view(preview).is_some_and(|view| test(view.read(cx)))
}

#[gpui::test]
fn a_video_plays_jumps_and_waits_for_the_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (preview, _, cx) = open_window(&folder, cx);
    use_viewer(&preview, cx);
    let bytes = include_bytes!("../../../../plugins/viewer-host/tests/files/clock.mp4");
    show(&preview, &folder.file("v.mp4", bytes), cx);
    wait(&preview, cx, is(|view| view.image.is_some() && view.at > 0.3));
    cx.simulate_keystrokes("k");
    cx.run_until_parked();
    let view = preview.read_with(cx, |preview, _| view(preview).unwrap());
    let now = |cx: &mut gpui::VisualTestContext| {
        std::thread::sleep(std::time::Duration::from_millis(150));
        cx.run_until_parked();
        view.read_with(cx, |view, _| (view.is_playing, view.at))
    };
    // On a busy PC, pictures from before it stopped arrive later. One that plays on would never rest.
    let rest = |cx: &mut gpui::VisualTestContext| {
        let mut last = now(cx);
        for _ in 0..10 {
            let next = now(cx);
            if next == last {
                break;
            }
            last = next;
        }
        last
    };
    let first = rest(cx);
    assert!(!first.0);
    assert_eq!(rest(cx), first);

    // Jumping shows the new picture although it is paused.
    cx.simulate_keystrokes("home");
    wait(&preview, cx, is(|view| view.at < 0.15));
    cx.simulate_keystrokes("shift-right");
    wait(&preview, cx, is(|view| view.at > 3.5));
    assert!(!rest(cx).0);

    // A hidden window needs no pictures.
    cx.simulate_keystrokes("home k");
    // A picture from before the jump may still arrive.
    wait(&preview, cx, is(|view| view.is_playing && (0.1..3.).contains(&view.at)));
    let window = cx.update(|window, _| window.window_handle());
    cx.simulate_window_visibility_change(window, WindowVisibility::Hidden);
    cx.run_until_parked();
    let hidden = rest(cx);
    assert!(!hidden.0);
    assert_eq!(rest(cx), hidden);
    cx.simulate_window_visibility_change(window, WindowVisibility::Visible);
    wait(&preview, cx, is(|view| !view.is_playing && view.at >= 3.9));
    // At its end it begins again.
    cx.simulate_keystrokes("k");
    wait(&preview, cx, is(|view| view.is_playing && view.at < 1.));
}

#[gpui::test]
fn a_sound_goes_on_in_a_hidden_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (preview, _, cx) = open_window(&folder, cx);
    use_viewer(&preview, cx);
    show(&preview, &folder.file("a.wav", samples::wav(3)), cx);
    wait(&preview, cx, is(|view| view.at > 0.2));
    let window = cx.update(|window, _| window.window_handle());
    cx.simulate_window_visibility_change(window, WindowVisibility::Hidden);
    wait(&preview, cx, is(|view| view.at > 0.8));
    // Another file does not begin louder or quieter than this one.
    let view = preview.read_with(cx, |preview, _| view(preview).unwrap());
    preview.read_with(cx, |preview, cx| assert!(Rc::ptr_eq(&preview.volume, &view.read(cx).volume)));
    show(&preview, &folder.file("b.wav", b"RIFF no sound"), cx);
    wait(&preview, cx, |preview, _| problem(preview).is_some());
}

#[test]
fn times_are_short() {
    assert_eq!([0., 7.9, 187., 3750.].map(clock), ["0:00", "0:07", "3:07", "1:02:30"]);
}
