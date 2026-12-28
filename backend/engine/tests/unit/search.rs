use std::time::Duration;

use super::*;
use crate::{Engine, session::find_drives};

struct TestFolder(crate::free_folder::FreeFolder);

impl TestFolder {
    /// Holds "disk" with three files, one of them in a folder, and "data" for the engine.
    fn new(name: &str) -> (Self, Engine) {
        let folder = crate::free_folder::free_folder(&format!("engine-search-{name}"));
        fs::create_dir_all(folder.join("disk/inner")).unwrap();
        fs::create_dir_all(folder.join("data")).unwrap();
        for file in ["report.txt", "old report.txt", "inner/report 2.txt"] {
            fs::write(folder.join("disk").join(file), "text").unwrap();
        }
        let engine = Engine::new(&folder.join("data"));
        (Self(folder), engine)
    }

    fn disk(&self) -> PathBuf {
        self.0.join("disk")
    }
}

fn last(engine: &Engine, scope: Scope) -> Result<Vec<String>, &'static str> {
    let running = engine.search.files(Words::parse("report").unwrap(), scope).unwrap();
    let answer = std::iter::from_fn(|| running.next_blocking()).last().unwrap()?;
    assert_eq!(answer.state, State::Complete);
    assert_eq!(answer.total, answer.found.len());
    Ok(answer.found.into_iter().map(|found| found.item.name).collect())
}

fn wait_until(right: impl Fn() -> bool) {
    let started = std::time::Instant::now();
    while !right() {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn without_the_index_the_folder_is_searched_live() {
    let (folder, engine) = TestFolder::new("live");
    let inside = last(&engine, Scope::Folder(folder.disk())).unwrap();
    assert_eq!(inside, ["report.txt", "old report.txt"], "best first, and nothing from below");
    let below = last(&engine, Scope::Below(folder.disk())).unwrap();
    assert_eq!(below, ["report.txt", "report 2.txt", "old report.txt"]);
    for scope in [Scope::Folder(folder.disk().join("gone")), Scope::Below(folder.disk().join("gone"))] {
        assert!(last(&engine, scope).is_err(), "a missing folder is an error, not an empty result");
    }
}

#[test]
fn the_index_answers_while_drives_are_read_and_forgets_a_deleted_file() {
    let (folder, engine) = TestFolder::new("index");
    // Without its thread, so none of this PC's drives is read.
    let session =
        Session::new(&folder.0.join("data/index"), Vec::new(), Arc::new(find_drives), Arc::default()).unwrap();
    let session = engine.search.index().use_for_test(session);
    let first = engine.search.files(Words::parse("report").unwrap(), Scope::Everywhere).unwrap();
    assert_eq!(first.next_blocking().unwrap().unwrap().state, State::ReadingDrives, "no drive is known yet");

    session.index.add_drive(&folder.disk()).unwrap();
    // The same job goes on until every name is there.
    let answer = std::iter::from_fn(|| first.next_blocking()).last().unwrap().unwrap();
    assert_eq!(answer.state, State::Complete);
    let names = || last(&engine, Scope::Everywhere).unwrap();
    wait_until(|| names().len() == 3);
    assert_eq!(last(&engine, Scope::Folder(folder.disk())).unwrap(), ["report.txt", "old report.txt"]);
    let explored = |view| engine.search.explore(view).unwrap().next_blocking().unwrap().unwrap();
    let Explored::Kinds(kinds) = explored(Explore::Kinds) else { panic!() };
    assert_eq!(kinds, [KindShare { ending: "txt".into(), files: 3, bytes: 12 }]);
    assert!(matches!(explored(Explore::Newest), Explored::Files(files) if files.len() == 3));

    let file = folder.disk().join("report.txt");
    let there = |path: &Path| engine.search.still_there(path.into()).unwrap().next_blocking().unwrap();
    assert!(there(&file));
    fs::remove_file(&file).unwrap();
    assert!(!there(&file));
    wait_until(|| names().len() == 2);
    session.index.close();
    assert!(fs::read_dir(folder.0.join("data/index")).unwrap().count() > 0, "the names were saved");
}

/// Making a link needs special rights, so this looks at one that every Windows has.
#[test]
fn a_folder_behind_a_link_is_noticed() {
    let shared = PathBuf::from(std::env::var_os("ProgramData").unwrap());
    assert!(!shared.ancestors().any(is_link));
    assert!(shared.join("Application Data").join("inner").ancestors().any(is_link));
}

#[test]
fn the_settings_turn_the_index_on_and_off() {
    let (_folder, engine) = TestFolder::new("setting");
    engine.settings.change(|settings| settings.index = false).unwrap();
    engine.search.start(&engine.settings);
    assert!(!engine.search.has_index());
    assert_eq!(engine.search.info().state, IndexState::Off);
    assert_eq!(engine.search.explore(Explore::Largest).unwrap().next_blocking(), Some(Err("index_is_off")));
    engine.settings.change(|settings| settings.index = true).unwrap();
    engine.search.follow(&engine.settings);
    // Off again long before the quiet time ends, so this PC's drives are not read.
    assert_eq!(engine.search.info().state, IndexState::Starting);
    engine.settings.change(|settings| settings.index = false).unwrap();
    engine.search.follow(&engine.settings);
    assert!(!engine.search.has_index());
}

#[test]
fn a_removed_app_leaves_the_list() {
    let (_folder, engine) = TestFolder::new("apps");
    let gone = App { name: "Gone".into(), launch_id: "Gone.For.Test".into() };
    *engine.search.0.apps.lock().unwrap() = [gone.clone()].into();
    let apps = engine.search.load_apps().unwrap().next_blocking().unwrap().unwrap();
    assert!(!apps.is_empty() && !apps.contains(&gone));
    assert!(apps.is_sorted_by_key(|app| app.name.to_lowercase()));
    assert_eq!(engine.search.apps().len(), apps.len());
}

#[test]
fn what_windows_search_does_not_know_is_found_by_ours() {
    let (folder, engine) = TestFolder::new("windows");
    // Windows Search leaves out the folder for temporary files, or it is turned off. Ours takes over in both cases.
    engine.settings.change(|settings| settings.search_with = SearchWith::Windows).unwrap();
    engine.search.follow(&engine.settings);
    let below = last(&engine, Scope::Below(folder.disk())).unwrap();
    assert_eq!(below, ["report.txt", "report 2.txt", "old report.txt"]);
}

#[test]
fn folders_are_found_by_a_few_letters_without_the_files() {
    let (folder, engine) = TestFolder::new("folders");
    fs::create_dir(folder.disk().join("Report folder")).unwrap();
    // Its name fits better, but it is hidden.
    fs::create_dir(folder.disk().join("repo")).unwrap();
    let hide = std::process::Command::new("attrib").arg("+h").arg(folder.disk().join("repo")).status();
    assert!(hide.unwrap().success());
    let session =
        Session::new(&folder.0.join("data/index"), Vec::new(), Arc::new(find_drives), Arc::default()).unwrap();
    let session = engine.search.index().use_for_test(session);
    session.index.add_drive(&folder.disk()).unwrap();
    let found = || -> Vec<ItemPath> {
        let job = engine.search.folders(Words::parse("repo").unwrap()).unwrap();
        std::iter::from_fn(|| job.next_blocking()).last().unwrap_or_default()
    };
    wait_until(|| found() == [folder.disk().join("Report folder"), folder.disk().join("repo")]);
    session.index.close();
}
