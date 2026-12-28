use super::*;
use backend_core::{items::SortBy, settings::Theme};

/// A store in a folder of its own under the system temp folder, removed at the end.
struct Data(PathBuf);

impl Data {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("settings-test-{test}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn store(&self) -> SettingsStore {
        SettingsStore::new(&Shared::new(&self.0))
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_edit_by_hand_is_followed_and_a_broken_one_is_told() {
    let data = Data::new("edit");
    let store = data.store();
    let watch = store.watch().unwrap();
    // Lets the watch see that there is no file yet.
    std::thread::sleep(REST / 2);
    fs::write(data.0.join("settings.json"), r#"{"theme":"dark"}"#).unwrap();
    assert_eq!(watch.next_blocking(), Some(SettingsNews::Changed));
    assert_eq!(store.read(|settings| settings.theme), Theme::Dark);
    fs::write(data.0.join("settings.json"), r#"{"theme":"#).unwrap();
    assert_eq!(watch.next_blocking(), Some(SettingsNews::NotUsed("broken")));
    assert_eq!(store.read(|settings| settings.theme), Theme::Dark);
}

#[test]
fn our_own_change_is_saved_and_is_no_news() {
    let data = Data::new("own");
    let store = data.store();
    let saved = store.change_later(|settings| settings.theme = Theme::Light).unwrap();
    assert_eq!(saved.next_blocking(), None);
    assert_eq!(data.store().read(|settings| settings.theme), Theme::Light);
    assert_eq!(store.reload(), Ok(false));
}

#[test]
fn trying_out_writes_nothing_and_the_next_change_saves_it() {
    let data = Data::new("try");
    let store = data.store();
    store.try_out(|settings| settings.theme = Theme::Dark);
    assert_eq!(store.read(|settings| settings.theme), Theme::Dark);
    assert!(!data.0.join("settings.json").exists());
    // An edit by hand in the middle of it changes the other fields only.
    fs::write(data.0.join("settings.json"), r#"{"theme":"light","show_hidden":true,"mine":1}"#).unwrap();
    assert_eq!(store.reload(), Ok(true));
    assert_eq!(store.read(|settings| (settings.theme, settings.show_hidden)), (Theme::Dark, true));
    store.change(|settings| settings.group_by = Some(SortBy::Date)).unwrap();
    let saved = data.store().read(Settings::clone);
    assert_eq!((saved.theme, saved.show_hidden, saved.group_by), (Theme::Dark, true, Some(SortBy::Date)));
    assert_eq!(saved.other["mine"], 1);
}

#[test]
fn the_newest_of_many_quick_changes_is_the_one_on_the_disk() {
    let data = Data::new("quick");
    let store = data.store();
    let jobs: Vec<_> = (0..50)
        .map(|number| store.change_later(move |settings| settings.index_skips = vec![format!("{number}")]).unwrap())
        .collect();
    assert_eq!(store.read(|settings| settings.index_skips[0].clone()), "49", "it counts at once");
    assert!(jobs.iter().all(|job| job.next_blocking().is_none()));
    assert_eq!(data.store().read(|settings| settings.index_skips.clone()), ["49"]);
}

#[test]
fn reading_never_waits_for_the_disk() {
    let data = Data::new("wait");
    let store = data.store();
    // As if a save took long.
    let _saving = lock(&store.file);
    assert_eq!(store.read(|settings| settings.theme), Theme::Automatic);
}

#[test]
fn a_change_that_cannot_be_saved_stays_in_use() {
    let data = Data::new("read-only");
    let store = data.store();
    let path = store.file_to_edit().unwrap().next_blocking().unwrap().unwrap();
    let mut access = fs::metadata(&path).unwrap().permissions();
    access.set_readonly(true);
    fs::set_permissions(&path, access.clone()).unwrap();
    let saved = store.change_later(|settings| settings.show_hidden = true).unwrap();
    assert_eq!(saved.next_blocking(), Some("read_only"));
    assert!(store.read(|settings| settings.show_hidden));
    #[expect(clippy::permissions_set_readonly_false, reason = "Windows only, and the file is removed next")]
    access.set_readonly(false);
    fs::set_permissions(&path, access).unwrap();
}

#[test]
fn a_broken_file_is_kept_and_a_damaged_database_is_told_once() {
    let data = Data::new("damaged");
    fs::write(data.0.join("settings.json"), "{").unwrap();
    fs::write(data.0.join("app.db"), "this is not a database, and long enough to look like one").unwrap();
    let store = data.store();
    assert_eq!(store.problem(), Some("broken"));
    assert!(data.0.join("settings.json.broken-1").exists());
    let _ = store.shared.with_store(|_| ());
    let watch = store.watch().unwrap();
    assert_eq!(watch.next_blocking(), Some(SettingsNews::DatabaseReplaced));
    assert!(store.shared.take_damaged_copy().is_none());
}
