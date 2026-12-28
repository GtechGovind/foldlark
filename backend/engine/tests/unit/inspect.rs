use std::fs;

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("engine-inspect-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn hidden_parts_and_other_names_are_listed_and_read() {
    let folder = Folder::new("parts");
    let file = folder.0.join("a.txt");
    fs::write(&file, "a").unwrap();
    fs::write(format!("{}:note", file.display()), "hidden text").unwrap();
    fs::write(format!("{}:raw", file.display()), [1, 0, 2]).unwrap();
    fs::hard_link(&file, folder.0.join("b.txt")).unwrap();
    let hood = Inspect.open(file).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(hood.names.len(), 1);
    assert!(hood.names[0].ends_with("b.txt"));
    let stream = |name: &str| hood.streams.iter().find(|stream| stream.name == name).unwrap().path.clone();
    let read = |name| Inspect.read(stream(name)).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(read("note").as_deref(), Some("hidden text"));
    assert_eq!(read("raw"), None);
    assert_eq!(Inspect.open(folder.0.join("gone")).unwrap().next_blocking().unwrap(), Err("not_found"));
}

#[test]
fn checksums_come_in_the_order_asked_for() {
    let folder = Folder::new("sums");
    let file = folder.0.join("a");
    fs::write(&file, "abc").unwrap();
    let job = Inspect.checksums(vec![(7, file), (3, folder.0.join("gone"))]).unwrap();
    let (number, sum) = job.next_blocking().unwrap();
    assert_eq!((number, &sum.unwrap()[..8]), (7, "ba7816bf"));
    assert_eq!(job.next_blocking(), Some((3, Err("not_found"))));
    assert!(job.next_blocking().is_none());
}
