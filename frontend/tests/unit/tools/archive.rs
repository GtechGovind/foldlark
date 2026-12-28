//! The dialog that makes an archive.

use std::{cell::RefCell, path::Path, rc::Rc};

use backend_core::settings::{Settings, Theme};
use gpui::{Empty, Modifiers, TestAppContext, VisualTestContext, size};
use gpui_component::Root;

use super::*;

fn open<'a>(names: &[&str], cx: &'a mut TestAppContext) -> (Rc<RefCell<Vec<Command>>>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_reduce_motion(true);
        crate::ui::theme::apply(&Settings { theme: Theme::Dark, ..Settings::default() }, cx);
    });
    let asked = Rc::new(RefCell::new(Vec::new()));
    let run: Run = {
        let asked = asked.clone();
        Rc::new(move |command, _, _| asked.borrow_mut().push(command))
    };
    let (_, cx) = cx.add_window_view(|window, cx| {
        let empty = cx.new(|_| Empty);
        Root::new(empty, window, cx)
    });
    let folder = ItemPath::from(r"C:\my photos");
    let items = names.iter().map(|name| folder.join(name)).collect();
    cx.update(|window, cx| make_archive(items, ItemKind::File, folder, run, window, cx));
    cx.run_until_parked();
    (asked, cx)
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there")).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

/// What was asked for, if anything.
fn packed(asked: &RefCell<Vec<Command>>) -> Option<(ItemPath, How)> {
    match asked.borrow_mut().pop()? {
        Command::Work(FileWork::Pack { to, how, .. }) => Some((to, how)),
        other => panic!("{other:?}"),
    }
}

#[gpui::test]
fn enter_makes_a_zip_with_the_name_of_the_file(cx: &mut TestAppContext) {
    let (asked, cx) = open(&["letter.txt"], cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let (to, how) = packed(&asked).unwrap();
    assert_eq!(to, Path::new(r"C:\my photos\letter.zip"));
    assert_eq!(how, How { format: Format::Zip, level: Level::Normal, password: None, part_size: None });
    assert!(cx.debug_bounds("archive-form").is_none(), "the dialog is gone");
    assert!(asked.borrow().is_empty(), "only once");
}

#[gpui::test]
fn many_files_get_the_name_of_their_folder_and_a_typed_one_wins(cx: &mut TestAppContext) {
    let (asked, cx) = open(&["a.txt", "b.txt"], cx);
    // The whole name is selected, so typing replaces it. Its ending may be typed too.
    cx.simulate_input("trip.ZIP");
    click("archive-make", cx);
    assert_eq!(packed(&asked).unwrap().0, Path::new(r"C:\my photos\trip.zip"));
}

#[gpui::test]
fn a_bad_name_keeps_the_dialog_open(cx: &mut TestAppContext) {
    let (asked, cx) = open(&["a.txt", "b.txt"], cx);
    cx.simulate_input("a:b");
    click("archive-make", cx);
    assert!(packed(&asked).is_none());
    assert!(cx.debug_bounds("archive-form").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.debug_bounds("archive-form").is_none(), "Escape gives up");
    assert!(packed(&asked).is_none());
}

#[gpui::test]
fn only_a_zip_takes_the_password(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::ui::theme::apply(&Settings { theme: Theme::Dark, ..Settings::default() }, cx);
    });
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let run: Run = Rc::new(move |command, _, _| seen.borrow_mut().push(command));
    let mut form = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let new = cx.new(|cx| Form::new(vec![r"C:\a.txt".into()], ItemKind::File, r"C:\".into(), run, window, cx));
        form = Some(new.clone());
        Root::new(new, window, cx)
    });
    let form = form.unwrap();
    for (format, wanted) in [(Format::Zip, Some(Password("secret".into()))), (Format::SevenZip, None)] {
        form.update_in(cx, |form, window, cx| {
            form.format = format;
            form.password.update(cx, |password, cx| password.set_value("secret", window, cx));
            form.make(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(packed(&asked).unwrap().1.password, wanted);
    }
}

#[gpui::test]
fn the_buttons_stay_in_sight_in_every_window(cx: &mut TestAppContext) {
    let (_, cx) = open(&["a.txt", "b.txt"], cx);
    // The smallest window, and a usual one.
    for (width, height) in [(640., 400.), (1200., 800.)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let form = cx.debug_bounds("archive-form").unwrap();
        let parts = cx.debug_bounds("archive-parts").unwrap();
        let make = cx.debug_bounds("archive-make").unwrap();
        assert!(parts.right() <= form.right(), "{parts:?} in {form:?}");
        assert!(form.top() >= px(0.) && make.bottom() <= px(height), "{form:?} and {make:?}");
    }
    // Nothing has to scroll when there is room.
    let (parts, make) = (cx.debug_bounds("archive-parts").unwrap(), cx.debug_bounds("archive-make").unwrap());
    assert!(parts.bottom() <= make.top(), "{parts:?} and {make:?}");
}
