//! Each folder keeps its own view, and rules give one to many folders.

use backend_core::{
    actions::ActionId,
    items::{Kind, SortBy},
    navigation::History,
    settings::{Applies, ColumnId, ViewSource},
};
use backend_engine::files::FolderEvent;
use gpui::TestAppContext;

use super::tests::{Test, TestFolder, many};
use super::*;

const PHOTOS: [&str; 4] = ["a.jpg", "b.jpg", "c.jpg", "d.txt"];

/// The width that is kept, also while no columns are on screen.
fn date_width(view: &FolderView) -> u16 {
    view.columns.iter().find(|column| column.id == ColumnId::Date).unwrap().width
}

impl Test<'_> {
    fn go(&mut self, folder: &TestFolder) {
        let place = Place::Folder(folder.0.clone());
        self.view.update_in(self.cx, |view, window, cx| view.open(History::new(place).current(), window, cx));
        self.until_ready();
    }

    fn until_ready(&mut self) {
        self.until("a view and rows", |view| view.state == State::Ready && view.origin.source.is_some());
    }

    /// How it is shown, how it is sorted, and where that comes from.
    fn view(&mut self) -> (ViewAs, SortBy, ViewSource) {
        let shown = self.view.read_with(self.cx, |view, cx| view.view(cx));
        (shown.view_as, shown.order.by, shown.source)
    }
}

#[gpui::test]
fn each_folder_opens_as_it_was_left(cx: &mut TestAppContext) {
    let (one, other) = (TestFolder::new(&PHOTOS), TestFolder::new(&PHOTOS));
    let mut test = Test::at(Place::Folder(one.0.clone()), cx);
    test.until_ready();
    assert_eq!(test.view(), (ViewAs::Rows, SortBy::Name, ViewSource::Usual));
    test.act(ActionId::ViewIcons);
    test.act(ActionId::SortBySize);
    // The next folder opens before zooming has come to rest.
    test.act(ActionId::LargerIcons);
    test.go(&other);
    assert_eq!(test.view(), (ViewAs::Rows, SortBy::Name, ViewSource::Usual));
    test.view.update(test.cx, |view, cx| view.set_column(&ColumnId::Date, 150., cx));
    test.go(&one);
    assert_eq!(test.view(), (ViewAs::Icons, SortBy::Size, ViewSource::Own));
    assert_eq!(test.view.read_with(test.cx, |view, _| (view.icon_size, date_width(view))), (120., 96));
    assert!(test.saved(|settings| settings.open_as == ViewAs::Rows && settings.sort_by == SortBy::Name));
    // What all folders do is weaker, until this view is forgotten.
    test.change(|settings| settings.open_as = ViewAs::Names);
    assert_eq!(test.view().0, ViewAs::Icons);
    test.act(ActionId::ResetView);
    test.until("the usual view", |view| view.origin.source == Some(ViewSource::Usual));
    assert_eq!(test.view(), (ViewAs::Names, SortBy::Name, ViewSource::Usual));
    test.go(&other);
    assert_eq!((test.view().2, test.view.read_with(test.cx, |view, _| date_width(view))), (ViewSource::Own, 150));
}

#[gpui::test]
fn a_rule_for_pictures_and_one_for_a_folder_can_be_made_and_removed(cx: &mut TestAppContext) {
    let (one, other, texts) =
        (TestFolder::new(&PHOTOS), TestFolder::new(&PHOTOS), TestFolder::new(&["a.txt", "b.txt", "c.txt"]));
    let mut test = Test::at(Place::Folder(one.0.clone()), cx);
    test.until_ready();
    test.act(ActionId::ViewIcons);
    test.act(ActionId::ViewSameContent);
    let content = ViewSource::Rule(Applies::Content(Kind::Image));
    let rule = content.clone();
    test.until("the rule", |view| view.origin.source.as_ref() == Some(&rule));
    test.go(&texts);
    assert_eq!(test.view(), (ViewAs::Rows, SortBy::Name, ViewSource::Usual));
    test.go(&other);
    assert_eq!(test.view(), (ViewAs::Icons, SortBy::Name, content.clone()));

    // The more exact rule wins, and without it the other one is back.
    test.act(ActionId::ViewNames);
    test.act(ActionId::ViewBelow);
    let path = ViewSource::Rule(Applies::Path(other.0.display().to_string()));
    let rule = path.clone();
    test.until("the other rule", |view| view.origin.source.as_ref() == Some(&rule));
    assert_eq!(test.view(), (ViewAs::Names, SortBy::Name, path));
    test.act(ActionId::ResetView);
    let rule = content.clone();
    test.until("the first rule", |view| view.origin.source.as_ref() == Some(&rule));
    assert_eq!(test.view().0, ViewAs::Icons);

    // An open folder follows when the rule is removed elsewhere. The window tells it about each change.
    test.change(|_| {});
    test.until("the same rule", |view| view.origin.source.is_some());
    test.change(|settings| settings.view_rules.clear());
    test.until("no rule", |view| view.origin.source == Some(ViewSource::Usual));
    assert_eq!(test.view().0, ViewAs::Rows);
}

#[gpui::test]
fn a_view_can_be_made_the_one_of_all_folders(cx: &mut TestAppContext) {
    let (one, other) = (TestFolder::new(&PHOTOS), TestFolder::new(&PHOTOS));
    let mut test = Test::at(Place::Folder(one.0.clone()), cx);
    test.until_ready();
    test.act(ActionId::SortByDate);
    test.act(ActionId::ViewEverywhere);
    test.go(&other);
    assert_eq!(test.view(), (ViewAs::Rows, SortBy::Date, ViewSource::Usual));
}

#[gpui::test]
fn a_change_before_the_view_is_found_wins(cx: &mut TestAppContext) {
    let mut test = Test::with(many(3), cx);
    test.act(ActionId::SortBySize);
    let view = backend_core::settings::View::default();
    let found = backend_engine::views::Found { view, source: ViewSource::Own, content: None };
    test.send(FolderEvent::View(found));
    assert_eq!(test.view().1, SortBy::Size);
}
