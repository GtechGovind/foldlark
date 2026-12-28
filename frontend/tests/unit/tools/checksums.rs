//! The page with checksums, in a window with real files.

use std::fs;

use backend_core::{actions::ActionId, navigation::Place};
use backend_engine::checksums::{HashKind, Sum};
use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};

use super::{Checksums, checksums::State};
use crate::{
    app::Command,
    window::{
        MainWindow,
        tests::{Folder, go, run, start, until},
    },
};

const SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const MD5: &str = "900150983cd24fb0d6963f7d28e17f72";

/// Opens the page for everything in a folder with these files.
fn open<'a>(
    files: &[(&str, &str)],
    cx: &'a mut TestAppContext,
) -> (Folder, Entity<MainWindow>, Entity<Checksums>, &'a mut VisualTestContext) {
    let (folder, view, cx) = start(cx, |_| Place::Home);
    let inside = folder.make("in");
    files.iter().for_each(|(name, text)| fs::write(inside.join(name), text).unwrap());
    go(&view, &inside, cx);
    until(cx, |cx| {
        cx.simulate_keystrokes("ctrl-a");
        run(&view, Command::Action(ActionId::Checksums), cx);
        view.read_with(cx, |view, _| view.checksums().is_some())
    });
    let page = view.read_with(cx, |view, _| view.checksums().unwrap());
    ready(&page, cx);
    (folder, view, page, cx)
}

fn ready(page: &Entity<Checksums>, cx: &mut VisualTestContext) {
    until(cx, |cx| page.read_with(cx, |page, _| page.state == State::Ready));
}

fn status(page: &Entity<Checksums>, cx: &mut VisualTestContext) -> String {
    page.read_with(cx, |page, cx| page.status(page.wanted(cx).as_deref()))
}

#[gpui::test]
fn a_pasted_checksum_is_compared_and_a_saved_list_checks_the_files_again(cx: &mut TestAppContext) {
    let (folder, view, page, cx) = open(&[("a.txt", "abc")], cx);
    assert_eq!(page.read_with(cx, |page, _| page.sums.clone()), [Sum::Made(SHA.into())]);
    let paste = |text: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let input = page.read(cx).compare.clone();
            input.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
            page.update(cx, |page, cx| page.follow_wanted(cx));
        });
        ready(&page, cx);
    };
    paste(&format!("{}  a.txt", SHA.to_uppercase()), cx);
    assert_eq!(status(&page, cx), "1 file, Matches");
    // An MD5 is shorter, so the page makes that kind.
    paste(MD5, cx);
    assert_eq!(page.read_with(cx, |page, _| page.kind), HashKind::Md5);
    assert_eq!(status(&page, cx), "1 file, Matches");
    paste(&MD5.replace('9', "8"), cx);
    assert_eq!(status(&page, cx), "1 file, No file matches");

    cx.update(|window, cx| page.update(cx, |page, cx| page.save(window, cx)));
    let list = folder.0.join(r"in\a.txt.md5");
    until(cx, |_| fs::read_to_string(&list).is_ok_and(|text| text == format!("{MD5} *a.txt\n")));
    fs::write(folder.0.join(r"in\a.txt"), "other").unwrap();
    let page = cx.update(|window, cx| {
        let run = page.read(cx).run.clone();
        cx.new(|cx| Checksums::new(vec![list.clone()], run, window, cx))
    });
    ready(&page, cx);
    assert_eq!(status(&page, cx), "1 file, 1 does not match");
    cx.update(|window, cx| page.read(cx).focus.clone().focus(window, cx));
    run(&view, Command::CloseCover, cx);
    assert!(view.read_with(cx, |view, _| view.checksums().is_none()));
}

#[gpui::test]
fn one_file_of_many_can_match_and_rows_copy_their_checksum(cx: &mut TestAppContext) {
    let (_folder, view, page, cx) = open(&[("a.txt", "abc"), ("b.txt", "b"), ("c.txt", "c")], cx);
    page.update(cx, |page, cx| page.go_to_row(usize::MAX, cx));
    assert_eq!(page.read_with(cx, |page, _| page.row), 2);
    cx.update(|_, cx| page.update(cx, |page, cx| page.copy_row(0, cx)));
    let copied = |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied(cx).as_deref(), Some(SHA));
    cx.update(|_, cx| page.update(cx, |page, cx| page.copy_all(cx)));
    assert_eq!(copied(cx).unwrap().lines().count(), 3);
    assert_eq!(status(&page, cx), "3 files");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.checksums().is_none()));
}
