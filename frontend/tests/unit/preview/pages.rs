use gpui::{Entity, Modifiers, MouseButton, ScrollDelta, TestAppContext, VisualTestContext};

use super::*;
use crate::preview::{
    Preview,
    content::Content,
    tests::{TestFolder, open_window, show, use_viewer, wait},
};

#[path = "../../../../plugins/viewer-host/tests/unit/samples.rs"]
pub mod samples;

fn view(preview: &Preview) -> Option<Entity<PagesView>> {
    if let Content::Pages(view) = &preview.shown.as_ref()?.content { Some(view.clone()) } else { None }
}

/// Opens a document whose pages have these words, and waits until the first ones are drawn and read.
fn open<'a>(
    folder: &TestFolder,
    words: &[&str],
    cx: &'a mut TestAppContext,
) -> (Entity<Preview>, Entity<PagesView>, &'a mut VisualTestContext) {
    let (preview, _, cx) = open_window(folder, cx);
    use_viewer(&preview, cx);
    show(&preview, &folder.file("a.pdf", samples::pdf(words)), cx);
    wait(&preview, cx, is_ready);
    let view = preview.read_with(cx, |preview, _| view(preview).unwrap());
    (preview, view, cx)
}

/// Nothing is drawn or read any more.
fn is_ready(preview: &Preview, cx: &gpui::App) -> bool {
    view(preview).is_some_and(|view| {
        let view = view.read(cx);
        let is_here = |page| view.drawn.get(&page).is_some_and(|drawn| drawn.image.is_some());
        view.drawing.is_none() && view.reading.is_none() && view.visible().all(is_here)
    })
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

#[gpui::test]
fn pages_scroll_and_zoom_and_only_near_ones_are_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let words: Vec<String> = (1..=60).map(|page| format!("page {page}")).collect();
    let (preview, view, cx) = open(&folder, &words.iter().map(String::as_str).collect::<Vec<_>>(), cx);
    assert_eq!(view.read_with(cx, |view, _| view.place()), (0, 60));
    cx.simulate_keystrokes("end");
    wait(&preview, cx, is_ready);
    view.read_with(cx, |view, _| {
        assert_eq!(view.place().0, 59);
        assert!(view.drawn.len() < 6 && !view.drawn.contains_key(&0));
    });
    cx.simulate_keystrokes("home pagedown up down");
    let before = view.read_with(cx, |view, _| (view.scrolled, view.drawn.len()));
    assert!(before.0 > 0.);

    // The wheel with Ctrl keeps the place under the pointer, and the page is drawn again with more pixels.
    let body = cx.debug_bounds("preview-pages").unwrap();
    let place = view.read_with(cx, |view, _| view.paper.at(view.scrolled, view.width()));
    cx.simulate_event(ScrollEvent {
        position: body.origin + point(px(400.), px(1.)),
        delta: ScrollDelta::Lines(point(0., 6.)),
        modifiers: Modifiers::control(),
        ..Default::default()
    });
    wait(&preview, cx, is_ready);
    view.update_in(cx, |view, window, _| {
        assert!(view.percent() > 140);
        assert_eq!(view.paper.at(view.scrolled + 1., view.width()), place);
        assert!(view.visible().all(|page| view.drawn[&page].width == view.pixels(page, window)));
    });
    // Too wide now, so it also moves to the side, and stops at its edge.
    for _ in 0..100 {
        cx.simulate_keystrokes("shift-right");
    }
    let aside = view.read_with(cx, |view, _| view.aside);
    assert!(aside > 100. && aside < 1000., "{aside}");
    cx.simulate_keystrokes("0");
    view.read_with(cx, |view, _| assert_eq!((view.percent(), view.aside), (100, 0.)));
}

#[gpui::test]
fn text_is_selected_and_copied(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (preview, view, cx) = open(&folder, &["first words", "second page", "third page"], cx);
    // Nothing is selected, so the key is for somebody else.
    view.update_in(cx, |view, window, cx| assert!(!view.control("c", window, cx)));

    let body = cx.debug_bounds("preview-pages").unwrap();
    let place = |view: &PagesView, page: usize, letter: usize| {
        let line = &view.letters[&page].lines[0];
        let (width, height) = view.paper.size(page, view.width());
        let x = f64::from(view.body.width) / 2. - width / 2. + f64::from(line.edges[letter]) * width;
        let middle = f64::from(line.top + line.bottom) / 2.;
        let y = view.paper.top(page, view.width()) - view.scrolled + middle * height;
        body.origin + point(px(x as f32), px(y as f32))
    };
    let (from, to) = view.read_with(cx, |view, _| (place(view, 0, 6), place(view, 1, 6)));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("ctrl-c");
    wait(&preview, cx, |preview, cx| super::tests::view(preview).unwrap().read(cx).copying.is_none());
    assert_eq!(clipboard(cx).unwrap(), "words\nsecond");

    // Two clicks take a word.
    for click_count in [1, 2] {
        let button = MouseButton::Left;
        cx.simulate_event(gpui::MouseDownEvent { position: from, button, click_count, ..Default::default() });
        cx.simulate_event(gpui::MouseUpEvent { position: from, button, click_count, ..Default::default() });
    }
    cx.simulate_keystrokes("ctrl-c");
    wait(&preview, cx, |preview, cx| super::tests::view(preview).unwrap().read(cx).copying.is_none());
    assert_eq!(clipboard(cx).unwrap(), "words");

    // Everything, with the pages that nobody has seen.
    view.update(cx, |view, _| view.letters.clear());
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    wait(&preview, cx, |preview, cx| super::tests::view(preview).unwrap().read(cx).copying.is_none());
    assert_eq!(clipboard(cx).unwrap(), "first words\nsecond page\nthird page");
}

#[gpui::test]
fn the_search_goes_from_place_to_place(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut words = vec!["nothing"; 40];
    (words[2], words[30]) = ("a needle and a needle", "Needle");
    let (preview, view, cx) = open(&folder, &words, cx);
    cx.simulate_keystrokes("ctrl-f");
    cx.run_until_parked();
    // These are keys of the preview too, but now they are only letters.
    cx.simulate_input("needle0-");
    assert_eq!(view.read_with(cx, |view, _| view.percent()), 100);
    cx.simulate_keystrokes("backspace backspace");
    let marks = |view: &PagesView, page| view.find.as_ref().map(|find| find.on(page).map(|(_, now)| now).collect());
    let is_at = |page: usize, now: Vec<bool>| {
        move |preview: &Preview, cx: &gpui::App| {
            let view = super::tests::view(preview).unwrap();
            marks(view.read(cx), page) == Some(now.clone()) && view.read(cx).visible().contains(&page)
        }
    };
    cx.executor().advance_clock(std::time::Duration::from_millis(300));
    wait(&preview, cx, is_at(2, vec![true, false]));
    wait(&preview, cx, |preview, cx| {
        let view = super::tests::view(preview).unwrap();
        marks(view.read(cx), 30) == Some(vec![false])
    });
    cx.simulate_keystrokes("enter");
    wait(&preview, cx, is_at(2, vec![false, true]));
    cx.simulate_keystrokes("enter");
    wait(&preview, cx, is_at(30, vec![true]));
    // After the last one comes the first.
    cx.simulate_keystrokes("enter");
    wait(&preview, cx, is_at(2, vec![true, false]));
    cx.simulate_keystrokes("shift-enter");
    wait(&preview, cx, is_at(30, vec![true]));

    // Escape closes only the search, and the next one the preview.
    cx.simulate_keystrokes("escape");
    assert!(view.read_with(cx, |view, _| view.find.is_none()));
    assert!(preview.read_with(cx, |preview, _| preview.is_open()));
    cx.simulate_keystrokes("escape");
    assert!(!preview.read_with(cx, |preview, _| preview.is_open()));
}

#[gpui::test]
fn a_password_is_asked_for(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (preview, _, cx) = open_window(&folder, cx);
    use_viewer(&preview, cx);
    let bytes = include_bytes!("../../../../plugins/viewer-host/tests/files/protected.pdf");
    show(&preview, &folder.file("p.pdf", bytes), cx);
    let asks = |preview: &Preview| matches!(&preview.shown.as_ref().unwrap().content, Content::Password(_));
    wait(&preview, cx, |preview, _| asks(preview));
    let question = |preview: &Preview| match &preview.shown.as_ref().unwrap().content {
        Content::Password(view) => view.entity_id(),
        _ => panic!(),
    };
    let first = preview.read_with(cx, |preview, _| question(preview));
    // A space and a minus are letters here.
    cx.simulate_input("no -");
    cx.simulate_keystrokes("enter");
    wait(&preview, cx, |preview, _| asks(preview) && question(preview) != first);
    cx.simulate_input("open");
    cx.simulate_keystrokes("enter");
    wait(&preview, cx, is_ready);
    // The keyboard is back, so the usual keys work.
    cx.simulate_keystrokes("+");
    let view = preview.read_with(cx, |preview, _| view(preview).unwrap());
    assert_eq!(view.read_with(cx, |view, _| view.percent()), 125);
    cx.simulate_keystrokes("space");
    assert!(!preview.read_with(cx, |preview, _| preview.is_open()));
}
