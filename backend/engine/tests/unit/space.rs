use std::{fs, sync::Arc};

use super::*;
use crate::{Engine, session::Session};

struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> (Self, Engine) {
        let folder = Self(env::temp_dir().join(format!("engine-space-{name}-{}", std::process::id())));
        // A test that was cut off may have left one behind.
        let _ = fs::remove_dir_all(&folder.0);
        fs::create_dir_all(folder.disk()).unwrap();
        let engine = Engine::new(&folder.0.join("data"));
        (folder, engine)
    }

    fn disk(&self) -> PathBuf {
        self.0.join("disk")
    }

    fn file(&self, name: &str, size: usize) {
        let path = self.disk().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0; size]).unwrap();
    }

    fn index(&self, engine: &Engine) -> Arc<Session> {
        let news = engine.search.index().news.clone();
        let nothing = Arc::new(|_: &dyn Fn() -> bool, _: &mut dyn FnMut(PathBuf)| {});
        let session = Session::new(&self.0.join("index"), Vec::new(), nothing, news).unwrap();
        session.index.add_drive(&self.disk()).unwrap();
        engine.search.index().use_for_test(session)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_map_follows_the_drive() {
    let (folder, engine) = TestFolder::new("map");
    folder.file("films/a.mkv", 5000);
    folder.file("note.txt", 10);
    let _session = folder.index(&engine);
    let running = engine.search.space(folder.disk()).unwrap();
    // The drive may not be read yet at first.
    let until = |right: &dyn Fn(&Space) -> bool| loop {
        if let Ok(space) = running.next_blocking().unwrap()
            && right(&space)
        {
            return space;
        }
    };
    let space = until(&|space| space.total.bytes == 5010);
    assert_eq!(space.parts[0].path, folder.disk().join("films"));
    assert_eq!(space.largest[0].path, folder.disk().join("films").join("a.mkv"));
    folder.file("films/b.mkv", 9000);
    assert_eq!(until(&|space| space.total.bytes == 14_010).largest[0].path, folder.disk().join(r"films\b.mkv"));
}

#[test]
fn a_folder_with_a_file_the_index_missed_is_not_called_empty() {
    let (folder, engine) = TestFolder::new("empty");
    fs::create_dir_all(folder.disk().join(r"empty\inside")).unwrap();
    fs::create_dir_all(folder.disk().join("filled")).unwrap();
    let session = folder.index(&engine);
    while session.index.space(&folder.disk(), 1, &|| false).unwrap().is_err() {
        std::thread::sleep(Duration::from_millis(20));
    }
    // From here on the index hears nothing any more.
    session.index.close();
    folder.file(r"filled\hidden", 1);
    // The index is asked directly first, and the look at the drive after it.
    let mut known = session.index.empty_folders(&folder.disk(), &[], 9, &|| false).unwrap().unwrap();
    assert_eq!(known, [folder.disk().join("empty"), folder.disk().join("filled")]);
    known.retain(|folder| only_folders(folder));
    assert_eq!(known, [folder.disk().join("empty")]);
    // Empty folders below the app data are never listed, and the folder for temporary files usually lies there.
    let local = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
    if folder.disk().starts_with(local.parent().unwrap()) {
        known.clear();
    }
    let found = engine.search.empty_folders(folder.disk()).unwrap().next_blocking();
    assert_eq!(found, Some(Ok(Empty { folders: known, has_more: false })));
}

#[test]
fn without_the_index_it_says_so() {
    let (folder, engine) = TestFolder::new("off");
    assert_eq!(engine.search.space(folder.disk()).unwrap().next_blocking(), Some(Err("index_is_off")));
    assert_eq!(engine.search.empty_folders(folder.disk()).unwrap().next_blocking(), Some(Err("index_is_off")));
}
