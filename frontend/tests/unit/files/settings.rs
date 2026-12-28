//! The settings of the file list, changed in the settings or in the list itself.

use backend_core::{
    actions::ActionId,
    items::SortBy,
    settings::{ColumnId, Typing},
};
use backend_engine::files::FolderEvent;
use gpui::{Modifiers, MouseButton, TestAppContext};

use super::tests::{Test, TestFolder, item, many, named, names, rows};
use super::*;

impl Test<'_> {
    /// Changes the settings as the settings page does, and tells the view.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings) + Send + 'static) {
        self.cx.update(|_, cx| Backend::engine(cx).settings.change(change).unwrap());
        self.cx.update(|_, cx| {
            let settings = Backend::engine(cx).settings.read(Settings::clone);
            crate::ui::theme::apply(&settings, cx);
        });
        self.view.update(self.cx, |view, cx| view.settings_changed(cx));
        self.cx.run_until_parked();
    }

    pub fn saved<T>(&mut self, read: impl FnOnce(&Settings) -> T) -> T {
        self.cx.update(|_, cx| Backend::engine(cx).settings.read(read))
    }
}

#[gpui::test]
fn an_open_folder_follows_the_settings(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    test.change(|settings| {
        settings.show_hidden = true;
        settings.show_protected = true;
        settings.show_endings = false;
        settings.sort_by = SortBy::Size;
        settings.sort_descending = true;
        settings.group_by = Some(SortBy::Date);
        settings.row_height = 52;
        settings.folders_first = false;
        settings.one_click = true;
    });
    test.view.read_with(test.cx, |view, _| {
        assert!(view.look.show.hidden && view.look.show.system && view.look.group == Some(SortBy::Date));
        assert_eq!((view.look.order.by, view.look.order.descending), (SortBy::Size, true));
        assert!(!view.look.order.folders_first);
        assert_eq!((view.line_height(), view.chosen.endings, view.chosen.one_click), (52., false, true));
    });
    test.change(|settings| {
        settings.open_as = ViewAs::Icons;
        settings.icon_size = 128;
    });
    assert_eq!(test.view.read_with(test.cx, |view, _| view.icons()), Some(128.));
}

#[gpui::test]
fn what_is_changed_in_the_list_is_saved(cx: &mut TestAppContext) {
    let mut test = Test::with(many(10), cx);
    test.change(|settings| settings.remember_views = false);
    test.act(ActionId::SortByDate);
    test.act(ActionId::ShowEndings);
    test.act(ActionId::ViewIcons);
    test.act(ActionId::LargerIcons);
    test.cx.executor().advance_clock(std::time::Duration::from_millis(500));
    let settings = test.cx.update(|_, cx| Backend::engine(cx).settings);
    test.until("the settings", |_| {
        settings.read(|now| {
            now.sort_by == SortBy::Date
                && now.sort_descending
                && !now.show_endings
                && now.open_as == ViewAs::Icons
                && now.icon_size == 120
        })
    });
    assert_eq!(test.view.read_with(test.cx, |view, _| view.icons()), Some(120.));
    assert!(test.saved(|settings| settings.thumbnails));
}

#[gpui::test]
fn one_click_on_a_name_opens_when_that_is_chosen(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt"]), cx);
    test.click(0, Modifiers::none());
    assert!(test.asked.borrow().is_empty());
    test.change(|settings| settings.one_click = true);
    test.click(1, Modifiers::control());
    assert!(test.asked.borrow().is_empty());
    test.click(1, Modifiers::none());
    assert!(matches!(test.asked.borrow_mut().pop(), Some(Command::Action(ActionId::Open))));
    assert_eq!(test.selected(), ["b.txt"]);
    // A drag is no click.
    let (from, to) = (test.at_row(0), test.at_row(1));
    test.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    test.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    test.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    assert!(test.asked.borrow().is_empty());
}

#[gpui::test]
fn without_thumbnails_no_file_is_read(cx: &mut TestAppContext) {
    let mut test = Test::with(many(10), cx);
    test.change(|settings| settings.thumbnails = false);
    test.cx.executor().advance_clock(std::time::Duration::from_millis(100));
    test.cx.run_until_parked();
    assert!(test.view.read_with(test.cx, |view, _| view.loaded_pictures().is_empty()));
}

#[gpui::test]
fn a_split_and_the_bin_have_no_column_names(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    let has = |view: &FolderView| (view.has_header(), view.column_width(&ColumnId::Type).is_some());
    assert_eq!(test.view.read_with(test.cx, |view, _| has(view)), (true, true));
    test.view.update(test.cx, |view, cx| view.set_split(true, cx));
    assert_eq!(test.view.read_with(test.cx, |view, _| has(view)), (false, false));
    test.view.update(test.cx, |view, cx| view.set_split(false, cx));
    test.view.update(test.cx, |view, _| view.place = Place::RecycleBin);
    test.send(FolderEvent::Rows(rows(vec![item("a.jpg"), item("b.jpg")])));
    assert_eq!(test.view.read_with(test.cx, |view, _| (has(view), view.facts().bin_size)), ((false, true), 20));
}

#[gpui::test]
fn cut_files_are_known_until_they_are_pasted(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    test.act(ActionId::SelectAll);
    let files = test.view.read_with(test.cx, |view, _| view.selected());
    test.cx.update(|_, cx| set_cut(files.clone(), cx));
    test.cx.run_until_parked();
    assert!(test.cx.update(|_, cx| cut::has_cut(cx) && cut::is_cut(&files[0], cx)));
    test.cx.update(|_, cx| set_cut(Vec::new(), cx));
    assert!(!test.cx.update(|_, cx| cut::has_cut(cx)));
}

#[gpui::test]
fn letters_go_into_the_filter_when_that_is_chosen(cx: &mut TestAppContext) {
    let folder = TestFolder::new(&["apple.txt", "bean.txt", "beet.txt"]);
    let mut test = Test::at(Place::Folder(folder.0.clone()), cx);
    test.until("rows", |view| view.state == State::Ready);
    test.cx.simulate_keystrokes("b");
    assert_eq!(test.selected(), ["bean.txt"]);
    test.change(|settings| settings.typing = Typing::Filter);
    test.cx.simulate_input("bee");
    test.until("fewer rows", |view| names(view) == ["beet.txt"]);
    assert_eq!(test.view.read_with(test.cx, |view, _| view.look.filter.clone()), "bee");
    // Typing in the list again starts a new filter.
    test.cx.simulate_keystrokes("enter");
    test.cx.simulate_input("app");
    test.until("other rows", |view| names(view) == ["apple.txt"]);
    test.cx.simulate_keystrokes("escape");
    test.until("all rows", |view| view.rows.visible.len() == 3);
}
