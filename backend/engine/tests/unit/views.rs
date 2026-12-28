//! Which view real folders open with, and what is remembered.

use std::fs;

use backend_core::settings::{Applies, ViewAs, ViewRule};

use super::*;
use crate::{
    Engine,
    files::{FolderEvent, Look, OpenFolder, Rows},
};

/// An app with its own data and folders of its own, removed at the end.
struct Test {
    folder: std::path::PathBuf,
    engine: Engine,
}

impl Test {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("engine-views-{name}-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self { engine: Engine::new(&folder.join("data")), folder }
    }

    fn make(&self, name: &str, files: &[&str]) -> Place {
        let folder = self.folder.join(name);
        fs::create_dir_all(&folder).unwrap();
        files.iter().for_each(|file| fs::write(folder.join(file), "test").unwrap());
        Place::Folder(folder)
    }

    fn open(&self, place: &Place) -> (Running<FolderEvent>, OpenFolder) {
        self.engine.files.open(place, Look::default(), Some(self.engine.views.clone())).unwrap()
    }

    /// The view that comes first, and the names in the rows after it.
    fn opens(&self, place: &Place) -> (Found, Vec<String>) {
        found(&self.open(place).0)
    }

    fn remember(&self, place: &Place, view: Option<View>) {
        let saving = self.engine.views.remember(place, view).unwrap();
        assert_eq!(saving.next_blocking(), None);
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        // The database may still be open.
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn found(events: &Running<FolderEvent>) -> (Found, Vec<String>) {
    let Some(FolderEvent::View(found)) = events.next_blocking() else { panic!("the view comes first") };
    (found, rows(events))
}

fn rows(events: &Running<FolderEvent>) -> Vec<String> {
    let Some(FolderEvent::Rows(Rows { items, visible, .. })) = events.next_blocking() else { panic!("then rows") };
    visible.iter().map(|&row| items[row].name.clone()).collect()
}

fn view(icon_size: u16) -> View {
    View { view_as: ViewAs::Icons, icon_size, sort_descending: true, ..View::default() }
}

#[test]
fn a_folder_opens_as_it_was_left() {
    let test = Test::new("own");
    let (one, other) = (test.make("one", &["a", "b"]), test.make("other", &["a", "b"]));
    assert_eq!(test.opens(&one).0.source, ViewSource::Usual);
    // The newest of many changes counts, also before it is saved.
    let saving: Vec<_> = [60, 70, 80].map(|size| test.engine.views.remember(&one, Some(view(size))).unwrap()).into();
    let (left, names) = test.opens(&one);
    assert_eq!((left.view, left.source, names), (view(80), ViewSource::Own, vec!["b".to_owned(), "a".to_owned()]));
    saving.iter().for_each(|saving| assert_eq!(saving.next_blocking(), None));
    assert_eq!(test.opens(&other).0.source, ViewSource::Usual);

    // After a restart too.
    let again = Engine::new(&test.folder.join("data"));
    assert_eq!(again.views.find(&one, &[]).view, view(80));
    again.settings.change(|settings| settings.remember_views = false).unwrap();
    assert_eq!(again.views.find(&one, &[]).source, ViewSource::Usual);

    // Forgotten while the folder is open.
    let (events, open) = test.open(&one);
    assert_eq!(found(&events).0.source, ViewSource::Own);
    test.remember(&one, None);
    open.find_view();
    let (now, names) = loop {
        // Rows of the old view may still be on their way.
        if let Some(FolderEvent::View(now)) = events.next_blocking() {
            break (now, rows(&events));
        }
    };
    assert_eq!((now.source, names), (ViewSource::Usual, vec!["a".to_owned(), "b".to_owned()]));
}

#[test]
fn rules_come_after_the_folders_own_view_and_the_exact_path_first() {
    let test = Test::new("rules");
    let photos = test.make("photos", &["1.jpg", "2.jpg", "3.jpg"]);
    let (inner, empty) = (test.make("photos/inner", &["1.jpg", "2.jpg", "3.jpg"]), test.make("empty", &[]));
    let applies = |place: &Place| {
        let Place::Folder(folder) = place else { panic!("a folder") };
        Applies::Path(folder.display().to_string())
    };
    let content = Applies::Content(Kind::Image);
    let rules = [(content.clone(), 50), (applies(&inner), 60)];
    let rules = rules.map(|(applies, size)| ViewRule { applies, view: view(size) });
    test.engine.settings.change(|settings| settings.view_rules = rules.into()).unwrap();
    let source = |place| {
        let (found, _) = test.opens(place);
        (found.source, found.view.icon_size)
    };
    assert_eq!(source(&photos), (ViewSource::Rule(content), 50));
    assert_eq!(source(&inner), (ViewSource::Rule(applies(&inner)), 60));
    assert_eq!(source(&empty), (ViewSource::Usual, 96));
    test.remember(&inner, Some(view(70)));
    assert_eq!(source(&inner), (ViewSource::Own, 70));
}
