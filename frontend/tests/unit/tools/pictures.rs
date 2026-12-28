//! The page that changes pictures, in a window with real files.

use std::fs;

use backend_core::{actions::ActionId, navigation::Place, operations::pictures::PictureFormat};
use gpui::TestAppContext;

use crate::{
    app::Command,
    window::tests::{go, messages, run, start, until},
};

/// One white pixel, without any compression.
fn bmp() -> Vec<u8> {
    let mut bytes = b"BM".to_vec();
    for number in [58_u32, 0, 54, 40, 1, 1, 1 | 24 << 16, 0, 4, 0, 0, 0, 0, 0x00FF_FFFF] {
        bytes.extend(number.to_le_bytes());
    }
    bytes
}

#[gpui::test]
fn only_the_pictures_are_changed_and_the_page_closes(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    fs::write(inside.join("a.bmp"), bmp()).unwrap();
    fs::write(inside.join("b.txt"), "text").unwrap();
    go(&view, &inside, cx);
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a");
        run(&view, Command::Action(ActionId::ChangePictures), cx);
        view.read_with(cx, |view, _| view.pictures().is_some())
    });
    let page = view.read_with(cx, |view, _| view.pictures().unwrap());
    // Nothing is chosen yet, so nothing happens.
    cx.update(|window, cx| page.update(cx, |page, cx| page.start(window, cx)));
    assert!(view.read_with(cx, |view, _| view.pictures().is_some()));
    assert!(!page.read_with(cx, |page, _| page.replace));
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.change.format = Some(PictureFormat::Png);
            page.start(window, cx);
        });
    });
    until(cx, |_| fs::read(inside.join("a.png")).is_ok_and(|bytes| bytes.starts_with(b"\x89PNG")));
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.pictures().is_none()));
    assert_eq!(fs::read(inside.join("a.bmp")).unwrap(), bmp());
    assert_eq!(fs::read_dir(&inside).unwrap().count(), 3);
}

#[gpui::test]
fn without_a_picture_the_page_does_not_open(cx: &mut TestAppContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    fs::write(inside.join("b.txt"), "text").unwrap();
    go(&view, &inside, cx);
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a");
        run(&view, Command::Action(ActionId::ChangePictures), cx);
        messages(cx) > 0
    });
    assert!(view.read_with(cx, |view, _| view.pictures().is_none()));
}
