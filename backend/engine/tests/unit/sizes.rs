use std::{fs, path::PathBuf};

use super::*;
use crate::{
    Engine,
    files::{FolderEvent, Look, Rows},
    session::Session,
};
use backend_core::{
    items::{SortBy, SortOrder},
    navigation::Place,
};

struct TestFolder(PathBuf);

impl TestFolder {
    /// "disk" has the folders "large" and "small" and the file "file.txt".
    fn new(name: &str) -> (Self, Engine) {
        let folder = Self(std::env::temp_dir().join(format!("engine-sizes-{name}-{}", std::process::id())));
        for (name, size) in [("large/deep/a", 3000), ("small/b", 10), ("file.txt", 100)] {
            let path = folder.0.join("disk").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![0; size]).unwrap();
        }
        let engine = Engine::new(&folder.0.join("data"));
        (folder, engine)
    }

    /// Reads "disk" into the index, and keeps following it.
    fn index(&self, engine: &Engine) -> Arc<Session> {
        let news = engine.search.index().news.clone();
        let nothing = Arc::new(|_: &dyn Fn() -> bool, _: &mut dyn FnMut(PathBuf)| {});
        let session = Session::new(&self.0.join("index"), Vec::new(), nothing, news).unwrap();
        session.index.add_drive(&self.0.join("disk")).unwrap();
        engine.search.index().use_for_test(session)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn next(running: &Running<FolderEvent>, right: impl Fn(&Rows) -> bool) -> Rows {
    loop {
        match running.next_blocking().unwrap() {
            FolderEvent::Rows(rows) if right(&rows) => return rows,
            FolderEvent::Failed { code, .. } => panic!("{code}"),
            _ => {}
        }
    }
}

#[test]
fn folders_get_their_sizes_by_themselves_and_keep_them_right() {
    let (folder, engine) = TestFolder::new("rows");
    let order = SortOrder { by: SortBy::Size, descending: false, ..SortOrder::default() };
    let place = Place::Folder(folder.0.join("disk"));
    let (running, _open) = engine.files.open(&place, Look { order, ..Look::default() }, None).unwrap();
    // The rows do not wait for the sizes.
    let first = next(&running, |rows| !rows.is_loading);
    assert!(first.sizes.is_empty() && first.items.len() == 3);

    let session = folder.index(&engine);
    let sized = next(&running, |rows| rows.sizes.len() == 2);
    let shown: Vec<_> =
        sized.visible.iter().map(|at| (sized.items[*at].name.as_str(), sized.items[*at].size)).collect();
    assert_eq!(shown, [("small", 10), ("large", 3000), ("file.txt", 100)]);
    assert_eq!(sized.places, None, "no item moved, so the selection and the scroll stay");

    fs::write(folder.0.join("disk/small/c"), vec![0; 5000]).unwrap();
    // As a search does, so that the change is not left for later.
    let words = backend_core::search::Words::parse("c").unwrap();
    session.index.search(&words, &crate::search::Scope::Everywhere, 1, &|| false);
    let grown = next(&running, |rows| rows.sizes["small"].bytes == 5010);
    assert_eq!(grown.items[grown.visible[0]].name, "large");
}

#[test]
fn changes_arrive_by_themselves_and_without_the_index_there_are_none() {
    let (folder, engine) = TestFolder::new("changes");
    let off = engine.search.changes(SystemTime::UNIX_EPOCH).unwrap();
    assert_eq!(off.next_blocking(), Some(Err("index_is_off")));
    drop(off);

    let session = folder.index(&engine);
    let running = engine.search.changes(SystemTime::UNIX_EPOCH).unwrap();
    let next = |right: &dyn Fn(&Changes) -> bool| loop {
        let changes = running.next_blocking().unwrap().unwrap();
        if right(&changes) {
            return changes;
        }
    };
    let first = next(&|changes| changes.since.is_some());
    assert!(first.list.is_empty());
    fs::remove_file(folder.0.join("disk/file.txt")).unwrap();
    let words = backend_core::search::Words::parse("c").unwrap();
    session.index.search(&words, &crate::search::Scope::Everywhere, 1, &|| false);
    let gone = next(&|changes| !changes.list.is_empty());
    assert_eq!((gone.list[0].note.what, gone.list[0].path.clone()), (What::Deleted, folder.0.join("disk/file.txt")));
}
