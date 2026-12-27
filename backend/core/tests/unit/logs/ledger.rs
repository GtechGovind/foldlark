use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let name = format!("ledger-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_connection_is_listed_at_once_and_later_with_how_much() {
    let folder = Folder::new();
    let (app, sharing) = (Ledger::new(&folder.0, "app"), Ledger::new(&folder.0, "sharing"));
    assert_eq!(app.read().unwrap(), []);
    let first = app.connect("example.org", Purpose::Update);
    std::thread::sleep(std::time::Duration::from_millis(5));
    let second = sharing.connect("192.168.1.7", Purpose::Sharing);
    second.sent(5);
    second.sent(7);
    second.received(3);
    assert!(app.read().unwrap().iter().all(|entry| entry.is_open));
    drop(second);
    let entries = sharing.read().unwrap();
    let newest = &entries[0];
    assert_eq!((newest.with.as_str(), newest.program.as_str()), ("192.168.1.7", "sharing"));
    assert_eq!((newest.sent, newest.received, newest.is_open), (12, 3, false));
    assert_eq!((entries[1].with.as_str(), entries[1].purpose), ("example.org", Purpose::Update));
    assert!(entries[1].is_open && entries[1].begun.elapsed().unwrap().as_secs() < 60);
    drop(first);
}

#[test]
fn a_cleared_list_stays_empty_when_an_older_connection_ends() {
    let folder = Folder::new();
    let ledger = Ledger::new(&folder.0, "app");
    let connection = ledger.connect("secret.example.org", Purpose::RemoteFiles);
    fs::copy(folder.0.join(FILE), folder.0.join(OLDER)).unwrap();
    // Another program can have it open.
    let held = File::open(folder.0.join(FILE)).unwrap();
    ledger.clear().unwrap();
    assert_eq!(ledger.read().unwrap(), []);
    drop(connection);
    assert_eq!(ledger.read().unwrap(), []);
    drop(held);
    for file in fs::read_dir(&folder.0).unwrap() {
        let text = fs::read_to_string(file.unwrap().path()).unwrap();
        assert!(!text.contains("secret"), "{text}");
    }
    ledger.clear().unwrap();
    ledger.clear().unwrap();
}

#[test]
fn a_long_list_drops_its_oldest_part_and_broken_lines_are_left_out() {
    let folder = Folder::new();
    let ledger = Ledger::new(&folder.0, "app");
    drop(ledger.connect("oldest", Purpose::Update));
    let mut file = OpenOptions::new().append(true).open(folder.0.join(FILE)).unwrap();
    file.write_all(&vec![b'x'; MOST_BYTES as usize]).unwrap();
    file.write_all(b"\n{\"begun\":{\"id\":\"a\"\n\xff\xfe\n").unwrap();
    drop(file);
    drop(ledger.connect("newer", Purpose::Update));
    let names = |ledger: &Ledger| ledger.read().unwrap().into_iter().map(|entry| entry.with).collect::<Vec<_>>();
    assert_eq!(names(&ledger), ["newer", "oldest"]);
    fs::rename(folder.0.join(FILE), folder.0.join(OLDER)).unwrap();
    drop(ledger.connect("newest", Purpose::Update));
    assert_eq!(names(&ledger), ["newest", "newer"]);
}

#[test]
fn many_at_the_same_time_never_mix_their_lines() {
    let folder = Folder::new();
    let ledger = Ledger::new(&folder.0, "app");
    std::thread::scope(|scope| {
        for number in 0..8 {
            let ledger = &ledger;
            scope.spawn(move || {
                for _ in 0..20 {
                    ledger.connect(&format!("pc-{number}"), Purpose::Nearby).sent(1);
                }
            });
        }
    });
    let entries = ledger.read().unwrap();
    assert_eq!(entries.len(), 160);
    assert!(entries.iter().all(|entry| entry.sent == 1 && !entry.is_open));
}

#[test]
fn a_purpose_of_a_newer_version_can_be_read() {
    let line = br#"{"begun":{"id":"a","at":5,"program":"new","with":"x","purpose":"moon"}}"#;
    let Written::Begun { purpose, .. } = serde_json::from_slice(line).unwrap() else { panic!() };
    assert_eq!(purpose, Purpose::Other);
}
