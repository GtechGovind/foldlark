use super::*;
use std::{
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::Duration,
};

/// A fresh folder under the system temp folder. It removes itself, also when a test fails.
pub(crate) struct TempFolder(pub PathBuf);

impl TempFolder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("backend-core-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Tells a test that it runs as a helper process, and in which folder.
const HELPER_FOLDER: &str = "BACKEND_CORE_TEST_FOLDER";

/// Runs one ignored test of this same program as another process, waits until it makes the file "ready", and kills it.
pub(crate) fn run_and_kill(test: &str, folder: &Path, after: Duration) {
    let _ = fs::remove_file(folder.join("ready"));
    let mut child: Child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", test])
        .env(HELPER_FOLDER, folder)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut ready = false;
    for _ in 0..2_000 {
        ready = folder.join("ready").exists();
        if ready {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    thread::sleep(after);
    let still_running = child.try_wait().unwrap().is_none();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(ready && still_running, "the helper must be killed in the middle of its work");
}

/// The folder of a helper process, or `None` when somebody runs all ignored tests by hand.
pub(crate) fn helper_folder() -> Option<PathBuf> {
    std::env::var_os(HELPER_FOLDER).map(PathBuf::from)
}

fn count(store: &Store) -> i64 {
    store.connection().query_row("SELECT count(*) FROM operations", [], |row| row.get(0)).unwrap()
}

fn add_pair(store: &Store) {
    let sql = "INSERT INTO operations (kind, started) VALUES ('copy', 1), ('move', 2)";
    store.write(|change| change.execute(sql, [])).unwrap();
}

#[test]
fn data_is_there_after_opening_again() {
    let folder = TempFolder::new();
    let path = folder.0.join("inside").join("data.db");
    let (store, damaged) = Store::open(&path).unwrap();
    assert_eq!(damaged, None);
    add_pair(&store);
    drop(store);
    let (store, damaged) = Store::open(&path).unwrap();
    assert_eq!((count(&store), damaged), (2, None));
}

#[test]
fn every_older_version_upgrades_without_losing_a_row() {
    // The real list plus two made-up later versions, so the way there is proven before we need it.
    let mut list = upgrades::ALL.to_vec();
    list.push("CREATE TABLE extra (id INTEGER PRIMARY KEY)");
    list.push("ALTER TABLE operations ADD COLUMN note TEXT NOT NULL DEFAULT 'none'");
    for old in 1..=list.len() {
        let mut connection = Connection::open_in_memory().unwrap();
        upgrades::run(&mut connection, &list[..old]).unwrap();
        for id in 1..=100 {
            connection.execute("INSERT INTO operations (id, kind, started) VALUES (?1, 'copy', ?1)", [id]).unwrap();
        }
        upgrades::run(&mut connection, &list).unwrap();
        let sum: (i64, i64) = connection
            .query_row("SELECT count(*), sum(started) FROM operations WHERE note = 'none'", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(sum, (100, 5050), "from version {old}");
    }
}

#[test]
fn a_failed_upgrade_changes_nothing() {
    let mut connection = Connection::open_in_memory().unwrap();
    upgrades::run(&mut connection, upgrades::ALL).unwrap();
    let mut list = upgrades::ALL.to_vec();
    list.extend(["CREATE TABLE extra (id INTEGER)", "not sql"]);
    assert_eq!(upgrades::run(&mut connection, &list), Err(StoreError::Failed));
    let version: usize =
        connection.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0)).unwrap() as usize;
    assert_eq!(version, upgrades::ALL.len());
    assert!(connection.execute("INSERT INTO extra VALUES (1)", []).is_err());
}

#[test]
fn a_newer_database_is_left_alone() {
    let folder = TempFolder::new();
    let path = folder.0.join("data.db");
    let (store, _) = Store::open(&path).unwrap();
    store.connection().pragma_update(None, "user_version", 999).unwrap();
    drop(store);
    let before = fs::read(&path).unwrap();
    assert_eq!(Store::open(&path).unwrap_err(), StoreError::TooNew);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn a_damaged_database_is_kept_as_a_copy_and_replaced() {
    let folder = TempFolder::new();
    let path = folder.0.join("data.db");
    for number in 1..=2 {
        fs::write(&path, "this is not a database, only text").unwrap();
        let (store, damaged) = Store::open(&path).unwrap();
        add_pair(&store);
        let copy = damaged.unwrap();
        assert!(copy.ends_with(format!("data.db.damaged-{number}")));
        assert_eq!(fs::read_to_string(copy).unwrap(), "this is not a database, only text");
    }
}

#[test]
fn damage_in_the_middle_is_found() {
    let folder = TempFolder::new();
    let path = folder.0.join("data.db");
    let (store, _) = Store::open(&path).unwrap();
    for _ in 0..2_000 {
        store.connection().execute("INSERT INTO operations (kind, started) VALUES (?1, 1)", ["copy"]).unwrap();
    }
    drop(store);
    let mut bytes = fs::read(&path).unwrap();
    let middle = bytes.len() / 4096 / 2 * 4096;
    bytes[middle..middle + 4096].fill(0xAA);
    fs::write(&path, &bytes).unwrap();
    let (store, damaged) = Store::open(&path).unwrap();
    assert_eq!(count(&store), 0);
    assert_eq!(fs::read(damaged.unwrap()).unwrap(), bytes);
}

#[test]
fn a_read_only_file_is_refused_and_memory_still_works() {
    let folder = TempFolder::new();
    let path = folder.0.join("data.db");
    drop(Store::open(&path).unwrap());
    set_read_only(&path, true);
    let result = Store::open(&path).map(drop);
    set_read_only(&path, false);
    assert_eq!(result, Err(StoreError::AccessDenied));
    let store = Store::in_memory().unwrap();
    add_pair(&store);
    assert_eq!(count(&store), 2);
}

pub(crate) fn set_read_only(path: &Path, read_only: bool) {
    let mut permissions = fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(read_only);
    fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn a_kill_while_saving_loses_nothing_that_was_saved() {
    let folder = TempFolder::new();
    for round in 0..5 {
        run_and_kill("store::tests::helper_saves_all_the_time", &folder.0, Duration::from_millis(20 + round * 13));
        let (store, damaged) = Store::open(&folder.0.join("data.db")).unwrap();
        assert_eq!(damaged, None);
        let saved: i64 = fs::read_to_string(folder.0.join("saved")).unwrap_or_default().lines().count() as i64;
        let rows = count(&store);
        assert_eq!(rows % 2, 0, "a change is saved as a whole");
        assert!(saved > 0 && rows / 2 >= saved, "{saved} changes were reported as saved, {} are there", rows / 2);
    }
}

#[test]
#[ignore = "started by the test above"]
fn helper_saves_all_the_time() {
    use std::io::Write;
    let Some(folder) = helper_folder() else { return };
    let (store, _) = Store::open(&folder.join("data.db")).unwrap();
    let mut saved = fs::OpenOptions::new().create(true).append(true).open(folder.join("saved")).unwrap();
    loop {
        add_pair(&store);
        saved.write_all(b"x\n").unwrap();
        fs::write(folder.join("ready"), "").unwrap();
    }
}

#[test]
fn the_log_shows_how_opening_went_and_nothing_private() {
    let folder = TempFolder::new();
    run_and_kill("store::tests::helper_writes_a_log", &folder.0, Duration::ZERO);
    let log = fs::read_to_string(folder.0.join("app.log")).unwrap();
    let mut events = Vec::new();
    for line in log.lines() {
        let line: serde_json::Value = serde_json::from_str(line).unwrap();
        events.push(line["event"].as_str().unwrap().to_owned());
    }
    let expected = [
        "app.log.ready",
        "store.open.start",
        "store.open.done",
        "store.upgrade.start",
        "store.upgrade.done",
        "store.open.start",
        "store.open.failed",
        "operation.conflict.asked",
        "operation.conflict.answered",
    ];
    assert_eq!(events, expected);
    assert!(!log.contains("private"));
}

#[test]
#[ignore = "started by the test above"]
fn helper_writes_a_log() {
    use crate::{
        items::ItemKind,
        logs::{flush, start_logging},
        operations::{Stamp, conflicts::*},
    };
    let Some(folder) = helper_folder() else { return };
    start_logging(&folder, "app").unwrap();
    drop(Store::open(&folder.join("private.db")).unwrap());
    // A folder where the file should be.
    fs::create_dir(folder.join("private")).unwrap();
    assert_eq!(Store::open(&folder.join("private")).map(drop), Err(StoreError::AccessDenied));
    let looks = Stamp { kind: ItemKind::File, size: 1, modified: None };
    let mut conflicts = Conflicts::new(false);
    let (from, to) = ("private a".into(), "private b".into());
    conflicts.found(Conflict { from, to, incoming: looks, existing: looks }, false);
    conflicts.answer(Answer::Skip, false);
    flush(Duration::from_secs(5));
    fs::write(folder.join("ready"), "").unwrap();
    thread::sleep(Duration::from_secs(60));
}
