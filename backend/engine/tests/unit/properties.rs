use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("engine-properties-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const NAMES: &[&str] = &["System.Title", "System.Media.Duration"];

fn read(items: Vec<PathBuf>) -> (Facts, Vec<Detail>, Contents) {
    let job = Properties.open(items, NAMES).unwrap();
    let Some(Event::Facts(facts)) = job.next_blocking() else { panic!("no facts") };
    let Some(Event::Details(details)) = job.next_blocking() else { panic!("no details") };
    let mut last = Contents::default();
    while let Some(Event::Contents(contents)) = job.next_blocking() {
        last = contents;
    }
    (*facts, details, last)
}

fn field(facts: &Facts, field: &Field) -> Value {
    facts.fields.iter().find(|(known, _)| known == field).unwrap().1.clone()
}

#[test]
fn one_file_tells_all_about_itself() {
    let folder = Folder::new();
    let file = folder.file("a.txt", "text");
    fs::write(format!("{}:Zone.Identifier", file.display()), "ZoneId=3\nHostUrl=https://example.com/a").unwrap();
    let (facts, details, contents) = read(vec![file]);
    assert_eq!(facts.about.as_ref().unwrap().size, 4);
    assert_eq!((facts.files, facts.folders), (1, 0));
    assert_eq!(facts.origin.as_ref().unwrap().from.as_deref(), Some("https://example.com/a"));
    assert_eq!(field(&facts, &Field::Hidden), Value::Same(None));
    assert!(details.is_empty());
    assert_eq!(contents, Contents { files: 1, bytes: 4, is_done: true, ..Default::default() });
}

#[test]
fn different_values_of_many_files_are_told() {
    let folder = Folder::new();
    let (one, two) = (folder.file("a.txt", "a"), folder.file("b.txt", "bc"));
    let mut rights = two.metadata().unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&two, rights.clone()).unwrap();
    let (facts, _, contents) = read(vec![one, two.clone()]);
    assert_eq!(facts.about, None);
    assert_eq!(field(&facts, &Field::ReadOnly), Value::Different);
    assert_eq!(field(&facts, &Field::Hidden), Value::Same(None));
    assert_eq!((contents.files, contents.bytes), (2, 3));
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(&two, rights).unwrap();
}

#[test]
fn details_are_joined_and_only_what_all_can_keep_can_change() {
    let folder = Folder::new();
    let frame: Vec<u8> = [0xFF, 0xFB, 0x90, 0x64].into_iter().chain([0; 413]).collect();
    let song = |name: &str, title: &str| {
        let path = folder.file(name, frame.repeat(200));
        let edit = backend_core::operations::edits::Edit {
            field: Field::Detail("System.Title".into()),
            before: None,
            after: Some(title.into()),
        };
        backend_system::operations::apply_edits(&path, &[edit]).unwrap();
        path
    };
    let (one, two, same) = (song("a.mp3", "A"), song("b.mp3", "B"), song("c.mp3", "A"));
    let (_, details, _) = read(vec![one.clone(), same]);
    assert_eq!((details[0].value.text(), details[0].can_change), (Some("A"), true));
    assert_eq!((details[1].name, details[1].can_change), ("System.Media.Duration", false));
    let (_, details, _) = read(vec![one.clone(), two]);
    assert_eq!((&details[0].value, details[0].can_change), (&Value::Different, true));
    let (_, details, _) = read(vec![one, folder.file("text.txt", "x")]);
    assert!(details.is_empty(), "{details:?}");
}

#[test]
fn everything_inside_a_folder_is_counted() {
    let folder = Folder::new();
    folder.file("in/a", "12");
    folder.file("in/deep/b", "345");
    let (facts, _, contents) = read(vec![folder.0.join("in")]);
    assert_eq!(facts.folders, 1);
    assert_eq!(contents, Contents { files: 2, folders: 1, bytes: 5, is_done: true, is_part: false });
}

#[test]
fn a_missing_file_says_so() {
    let folder = Folder::new();
    let job = Properties.open(vec![folder.0.join("gone")], NAMES).unwrap();
    assert!(matches!(job.next_blocking(), Some(Event::Failed("not_found"))));
    assert!(job.next_blocking().is_none());
}

#[test]
fn folders_and_libraries_have_more_to_change() {
    let folder = Folder::new();
    let (facts, ..) = read(vec![folder.0.clone()]);
    assert_eq!(field(&facts, &Field::FolderIcon), Value::Same(None));
    let library = "<libraryDescription xmlns=\"http://schemas.microsoft.com/windows/2009/library\"/>";
    let (facts, ..) = read(vec![folder.file("a.library-ms", library)]);
    assert_eq!(field(&facts, &Field::LibraryFolders), Value::Same(None));
    // What only has the ending is a file like any other.
    let (facts, ..) = read(vec![folder.file("a.lnk", "text")]);
    assert!(!facts.fields.iter().any(|(field, _)| *field == Field::ShortcutTarget));
}

/// Only reads. Which health the disk of this PC has is not for a test to say.
#[test]
fn a_whole_drive_tells_its_space_and_health_and_is_not_counted() {
    let drive = PathBuf::from(std::env::var("SystemDrive").unwrap() + "\\");
    let job = Properties.open(vec![drive], NAMES).unwrap();
    let events: Vec<_> = std::iter::from_fn(|| job.next_blocking()).collect();
    let [Event::Facts(facts), Event::Details(details), Event::Drive(volume), Event::Disk(Some(disk))] = &events[..]
    else {
        panic!("{events:?}")
    };
    assert!(facts.is_drive && details.is_empty() && volume.space.total > volume.space.free);
    assert_ne!(disk.condition, Condition::Asleep);
}

#[test]
fn a_drive_that_is_gone_still_opens() {
    // A letter that nobody has, or else there is nothing to test.
    let gone =
        (b'B'..=b'Z').map(|letter| PathBuf::from(format!("{}:\\", char::from(letter)))).find(|root| !root.exists());
    let Some(gone) = gone else { return };
    let job = Properties.open(vec![gone], NAMES).unwrap();
    assert!(matches!(job.next_blocking(), Some(Event::Facts(facts)) if facts.is_drive && facts.about.is_none()));
    let last = std::iter::from_fn(|| job.next_blocking()).last();
    assert!(matches!(last, Some(Event::Disk(None))), "{last:?}");
}

#[test]
fn only_the_top_of_a_drive_is_a_drive() {
    let is = |path: &str| whole_drive(&[path.into()]).is_some();
    assert!(is(r"C:\") && is(r"d:\"));
    assert!(!is(r"C:\a") && !is(r"\\server\share\") && !is(r"\\.\@Office\"));
    assert_eq!(whole_drive(&[r"C:\".into(), r"D:\".into()]), None);
}
