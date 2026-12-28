use super::*;

#[test]
fn files_from_earlier_are_named_before_anything_is_written() {
    let folder = std::env::temp_dir().join(format!("engine-burning-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    for name in ["Photo.jpg", "old secret.txt", "photo (2).jpg", "Desktop.ini"] {
        fs::write(folder.join(name), "text").unwrap();
    }
    let mut found = others(&folder, &[PathBuf::from(r"C:\pictures\photo.jpg")]).unwrap();
    found.sort();
    let all = ["photo.jpg", "photo (2).jpg", "old secret.txt"].map(|name| folder.join(name));
    let none = others(&folder, &all).unwrap();
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(found, ["old secret.txt", "photo (2).jpg"]);
    assert!(none.is_empty(), "{none:?}");
    assert_eq!(others(&folder, &all), Err(ShellError::NotFound));
}

/// Only asks.
#[test]
fn whether_a_disc_can_be_burned_is_said_once() {
    let archives = crate::archives::Archives::new(Path::new(""));
    let job = Drives::new(&archives).can_burn().unwrap();
    assert!(job.next_blocking().is_some());
    assert_eq!(job.next_blocking(), None);
}
