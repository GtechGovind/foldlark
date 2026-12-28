use std::collections::BTreeMap;

use backend_core::{
    navigation::{SavedSession, SavedWindow},
    settings::{Settings, ThemeFile},
};

use super::*;
use crate::last_session::LastTime;
use crate::operations::{Event, Task, test_place::Place};

/// Every file below `folder` with what is in it.
fn all_files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.append(&mut all_files(&path));
        } else {
            found.insert(path.clone(), fs::read(&path).unwrap());
        }
    }
    found
}

fn run(engine: &Engine, task: Task) -> usize {
    let job = engine.operations.start(task).unwrap();
    loop {
        if let Event::Finished(summary) = job.next_blocking().unwrap() {
            assert_eq!(summary.problem, None);
            return summary.done;
        }
    }
}

#[test]
fn a_private_copy_leaves_no_trace() {
    let place = Place::new();
    let (data, temp) = (place.folder("user"), place.folder("temp"));
    let (secret, other) = (place.file("files/secret.txt", "1"), place.file("files/usual.txt", "2"));
    {
        // The user's own copy has a history, a pin and settings.
        let usual = Engine::new(&data);
        usual.settings.change(|settings| settings.show_hidden = true).unwrap();
        assert_eq!(run(&usual, Task::Rename { item: other.clone(), name: "usual 2.txt".into() }), 1);
        while usual.home.pin(&place.path("files")).unwrap().next_blocking().is_some() {}
        let shared = place.folder("cloud").to_string_lossy().into_owned();
        usual.settings.change(|settings| settings.shared_folder = shared).unwrap();
        usual.themes.save_new(ThemeFile::default()).unwrap().next_blocking().unwrap().unwrap();
    }
    let before = all_files(&data);
    assert!(before.len() >= 2, "settings and database");

    let folder = PrivateFolder::new(&temp).unwrap();
    let engine = Engine::private(&data, &folder).unwrap();
    assert!(engine.is_private && engine.settings.read(|settings| settings.show_hidden && !settings.index));
    assert!(engine.home.pins().is_empty());
    assert_eq!(fs::read_dir(folder.path.join("themes")).unwrap().count(), 1);
    assert!(engine.settings.read(|settings| settings.shared_folder.is_empty()));
    assert_eq!(run(&engine, Task::Rename { item: secret.clone(), name: "renamed.txt".into() }), 1);
    engine.home.opened(&place.path("files/renamed.txt"), false);
    while engine.home.pin(&place.path("files")).unwrap().next_blocking().is_some() {}
    engine.settings.change(|settings| settings.show_hidden = false).unwrap();
    engine.search.start(&engine.settings);
    engine.search.close();

    // Nor does it keep its windows, not even for itself.
    engine.last_session.save(SavedSession { windows: vec![SavedWindow::default()], closed: Vec::new() });
    engine.last_session.finish();
    assert_eq!(engine.last_session.take(), LastTime::Nothing);
    assert!(!folder.path.join("session.json").exists());

    // Undo works, also after more work.
    assert_eq!(engine.operations.history(10).unwrap().next_blocking().unwrap().unwrap().entries.len(), 1);
    assert_eq!(run(&engine, Task::Undo(None)), 1);
    assert!(secret.exists());

    // Not even its own folder knows a name, for the case that it cannot be deleted.
    for (file, bytes) in all_files(&folder.path) {
        assert!(!String::from_utf8_lossy(&bytes).contains("secret"), "{}", file.display());
    }
    drop((engine, folder));
    assert_eq!(all_files(&data), before);
    assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
    let usual = Engine::new(&data);
    assert_eq!(usual.operations.history(10).unwrap().next_blocking().unwrap().unwrap().entries.len(), 1);
}

#[test]
fn a_new_user_can_start_with_a_private_copy() {
    let place = Place::new();
    let (data, temp) = (place.path("never made"), place.folder("temp"));
    let folder = PrivateFolder::new(&temp).unwrap();
    let engine = Engine::private(&data, &folder).unwrap();
    let is_usual = |now: &Settings| Settings { index: true, keep_running: true, ..now.clone() } == Settings::default();
    assert!(engine.settings.read(is_usual));
    assert!(!data.exists());
}

#[test]
fn what_a_crash_left_is_cleaned_up_and_nothing_else() {
    let place = Place::new();
    let temp = place.folder("temp");
    let crashed = place.file("temp/foldlark-private-1-a/thumbnails/1.thumb", "x");
    let other = place.file("temp/other/a.txt", "x");
    let running = PrivateFolder::new(&temp).unwrap();
    clean_up(&temp);
    assert!(!crashed.exists() && other.exists() && running.path.exists());
    clean_up(&place.path("never made"));
}
