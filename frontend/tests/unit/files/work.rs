//! Renaming, dragging and dropping, without a real window. Nothing here changes a file.

use backend_engine::files::FolderEvent;
use gpui::{ExternalPaths, FileDropEvent, Modifiers, MouseButton, TestAppContext};

use super::tests::{Test, item, named, rows};
use super::*;
use crate::app::FileWork;
use backend_core::actions::ActionId;

const HERE: &str = r"C:\made up";

fn path(name: &str) -> ItemPath {
    ItemPath::from(HERE).join(name)
}

impl Test<'_> {
    /// The text of the rename box, its selected part, and what is wrong.
    fn renaming(&mut self) -> Option<(String, String, Option<String>)> {
        self.view.read_with(self.cx, |view, cx| view.rename_facts(cx))
    }

    fn renamed(&mut self) -> Option<(ItemPath, String)> {
        match self.asked.borrow_mut().pop() {
            Some(Command::Work(FileWork::Rename { item, name })) => Some((item, name)),
            None => None,
            other => panic!("something else was asked: {other:?}"),
        }
    }

    fn drop_files(&mut self, files: &[ItemPath], row: usize, keys: Modifiers) -> Option<Command> {
        let position = self.at_row(row);
        self.cx.simulate_modifiers_change(keys);
        self.cx
            .simulate_event(FileDropEvent::Entered { position, paths: ExternalPaths(files.iter().cloned().collect()) });
        self.cx.simulate_event(FileDropEvent::Pending { position });
        assert!(self.view.read_with(self.cx, |view, _| view.pointer.over.is_some()));
        self.cx.simulate_event(FileDropEvent::Submit { position });
        assert!(self.view.read_with(self.cx, |view, _| view.pointer.over.is_none()));
        self.asked.borrow_mut().pop()
    }
}

#[gpui::test]
fn f2_selects_the_name_and_tab_goes_to_the_next(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.b.txt", "c.txt"]), cx);
    test.click(0, Modifiers::default());
    test.act(ActionId::Rename);
    assert_eq!(test.renaming().unwrap(), ("a.b.txt".into(), "a.b".into(), None));
    test.cx.simulate_input("new");
    test.cx.simulate_keystrokes("tab");
    assert_eq!(test.renamed(), Some((path("a.b.txt"), "new.txt".into())));
    assert_eq!(test.renaming().unwrap(), ("c.txt".into(), "c".into(), None));
    assert_eq!(test.selected(), ["c.txt"]);
    // Only capital letters.
    test.cx.simulate_input("C");
    test.cx.simulate_keystrokes("enter");
    assert_eq!(test.renamed(), Some((path("c.txt"), "C.txt".into())));
    assert!(test.renaming().is_none());
}

#[gpui::test]
fn bad_names_are_explained_and_never_saved(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt"]), cx);
    test.click(0, Modifiers::default());
    test.act(ActionId::Rename);
    test.cx.simulate_input("wh?t");
    assert_eq!(test.renaming().unwrap().2.unwrap(), "A name cannot have ? in it.");
    test.cx.simulate_keystrokes("enter");
    assert!(test.renaming().is_some() && test.renamed().is_none());
    // A taken name may be tried. The user is asked then.
    test.cx.simulate_keystrokes("ctrl-a");
    test.cx.simulate_input("B.TXT");
    assert_eq!(test.renaming().unwrap().2.unwrap(), "There is already an item with this name.");
    test.cx.simulate_keystrokes("escape");
    assert!(test.renaming().is_none() && test.renamed().is_none());
    assert_eq!(test.selected(), ["a.txt"]);
}

#[gpui::test]
fn the_box_stays_with_its_file(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["b.txt", "c.txt"]), cx);
    test.click(1, Modifiers::default());
    test.act(ActionId::Rename);
    test.cx.simulate_input("new");
    // "b.txt" is deleted and "a.txt" is made while typing.
    let after = Rows { places: Some(vec![None, Some(0), Some(1)]), ..named(&["c.txt", "a.txt"]) };
    test.send(FolderEvent::Rows(after));
    assert_eq!(test.renaming().unwrap().0, "new.txt");
    // A click elsewhere saves.
    test.click(5, Modifiers::default());
    assert_eq!(test.renamed(), Some((path("c.txt"), "new.txt".into())));
}

#[gpui::test]
fn dropped_files_go_to_the_folder_under_the_pointer(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["sub", "a.txt"]), cx);
    let files = [ItemPath::from(r"C:\other\x.txt")];
    let asked = test.drop_files(&files, 0, Modifiers::default());
    assert!(matches!(asked, Some(Command::Work(FileWork::Copy { items, to })) if items == files && to == path("sub")));
    let asked = test.drop_files(&files, 1, Modifiers::shift());
    assert!(matches!(asked, Some(Command::Work(FileWork::Move { to, .. })) if to.as_os_str() == HERE));
    let asked = test.drop_files(&files, 5, Modifiers::alt());
    assert!(matches!(asked, Some(Command::Work(FileWork::Link { to, .. })) if to.as_os_str() == HERE));
}

#[gpui::test]
fn a_drop_that_cannot_work_asks_for_nothing(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["sub", "a.txt"]), cx);
    // The folder that is open, into itself.
    assert!(test.drop_files(&[HERE.into()], 0, Modifiers::shift()).is_none());
    // A file that is already here.
    assert!(test.drop_files(&[path("a.txt")], 5, Modifiers::shift()).is_none());
    test.view.update(test.cx, |view, _| view.place = Place::RecycleBin);
    assert!(test.drop_files(&[r"C:\x.txt".into()], 5, Modifiers::default()).is_none());
}

#[gpui::test]
fn dragging_a_selected_item_keeps_the_whole_selection(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt", "c.txt"]), cx);
    test.act(ActionId::SelectAll);
    let (from, to) = (test.at_row(0), test.at_row(2));
    test.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    test.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(test.selected().len(), 3);
    // Without a drag, the click selects only that one.
    test.click(1, Modifiers::default());
    assert_eq!(test.selected(), ["b.txt"]);
}

#[gpui::test]
fn a_drag_with_the_right_button_asks_what_to_do(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["sub", "a.txt"]), cx);
    let (from, to) = (test.at_row(1), test.at_row(0));
    test.cx.simulate_mouse_down(from, MouseButton::Right, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Right, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Right, Modifiers::default());
    test.cx.simulate_mouse_up(to, MouseButton::Right, Modifiers::default());
    test.cx.run_until_parked();
    // The second line of the menu.
    test.cx.simulate_keystrokes("down down enter");
    test.cx.run_until_parked();
    let asked = test.asked.borrow_mut().pop();
    assert!(
        matches!(&asked, Some(Command::Work(FileWork::Move { items, to })) if *items == [path("a.txt")] && *to == path("sub")),
        "{asked:?}"
    );
}

#[gpui::test]
fn the_recycle_bin_gives_the_place_inside_it(cx: &mut TestAppContext) {
    let mut test = Test::with(Rows::default(), cx);
    test.view.update(test.cx, |view, _| view.place = Place::RecycleBin);
    let bin = |name: &str| backend_engine::files::InBin { path: name.into(), original: r"C:\one\a.txt".into() };
    let new = Rows { bin: vec![bin("first"), bin("second")].into(), ..rows(vec![item("a.txt"), item("a.txt")]) };
    test.send(FolderEvent::Rows(new));
    test.click(1, Modifiers::default());
    assert_eq!(test.selected(), ["second"]);
    test.act(ActionId::Rename);
    assert!(test.renaming().is_none());
}

#[gpui::test]
fn every_state_and_label_can_be_drawn(cx: &mut TestAppContext) {
    let mut test = Test::with(Rows::default(), cx);
    test.send(FolderEvent::NotWatched);
    for code in ["access_denied", "not_found", "not_a_folder", "bad_path", "drive_gone", "network", "other"] {
        test.send(FolderEvent::Failed { code, above: Some(HERE.into()) });
        assert_eq!(
            test.view.read_with(test.cx, |view, _| view.state.clone()),
            State::Failed { code, above: Some(HERE.into()) }
        );
    }
    let mut hidden = item("sub");
    hidden.hidden = true;
    test.send(FolderEvent::Rows(rows(vec![hidden, item("a.exe"), item("b")])));
    for action in [ActionId::ViewIcons, ActionId::ShowEndings, ActionId::ViewDetails] {
        test.act(action);
    }
}

#[gpui::test]
fn showing_hidden_files_is_remembered(cx: &mut TestAppContext) {
    let mut test = Test::with(Rows::default(), cx);
    test.act(ActionId::ShowHidden);
    let engine = test.cx.update(|_, cx| Backend::engine(cx));
    test.until("the setting", |view| view.look.show.hidden && engine.settings.read(|settings| settings.show_hidden));
}

#[gpui::test]
fn files_dropped_on_a_program_go_to_it(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "run.exe"]), cx);
    let (from, to) = (test.at_row(0), test.at_row(1));
    test.cx.simulate_mouse_down(from, MouseButton::Right, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Right, Modifiers::default());
    test.cx.simulate_mouse_move(to, MouseButton::Right, Modifiers::default());
    let how = test.view.read_with(test.cx, |view, _| view.pointer.over.as_ref().map(|over| over.how));
    assert_eq!(how, Some(Ok(input::drag::How::Give)));
    test.cx.simulate_mouse_up(to, MouseButton::Right, Modifiers::default());
    // Tests have no plugin, so nothing starts and the user is told.
    let asked = test.asked.clone();
    test.until("the answer", |_| !asked.borrow().is_empty());
    assert!(matches!(asked.borrow()[0], Command::Tell("menus.problem.no_plugin")));
}
