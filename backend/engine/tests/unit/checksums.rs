use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const ABC_BLAKE3: &str = "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85";
const ABC_MD5: &str = "900150983cd24fb0d6963f7d28e17f72";

struct TestFolder(PathBuf);

impl TestFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("engine-sums-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(path.join("sub")).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, text: &[u8]) -> PathBuf {
        fs::write(self.0.join(name), text).unwrap();
        self.0.join(name)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn files_door() -> Files {
    crate::Engine::new(&std::env::temp_dir().join("engine-sums-no-data")).files
}

/// The names with what came out, and the lines nobody knows.
type Checked = (Vec<(String, Sum)>, usize);

fn all(running: Running<SumEvent>) -> Result<Checked, &'static str> {
    let (mut names, mut sums, mut others) = (Vec::new(), Vec::new(), 0);
    while let Some(event) = running.next_blocking() {
        match event {
            SumEvent::Files { files, other_lines, .. } => {
                names = files.into_iter().map(|file| file.name.to_string_lossy().into_owned()).collect();
                others = other_lines;
            }
            SumEvent::Sum(at, sum) => {
                assert_eq!(at, sums.len());
                sums.push(sum);
            }
            SumEvent::Progress(_) => {}
            SumEvent::Failed(code) => return Err(code),
        }
    }
    Ok((names.into_iter().zip(sums).collect(), others))
}

#[test]
fn a_folder_gives_one_line_for_each_file_and_the_list_checks_them_again() {
    let folder = TestFolder::new();
    let files = [folder.0.join("sub"), folder.file("a.txt", b"abc")];
    folder.file("sub/b.txt", b"abc");
    for (kind, hash) in [(HashKind::Sha256, ABC), (HashKind::Blake3, ABC_BLAKE3), (HashKind::Md5, ABC_MD5)] {
        let (sums, _) = all(files_door().make_checksums(files.to_vec(), kind).unwrap()).unwrap();
        let made = |name: &str| (name.to_owned(), Sum::Made(hash.into()));
        assert_eq!(sums, [made(r"sub\b.txt"), made("a.txt")]);
        let list = write_list(sums.iter().map(|(name, _)| (hash, Path::new(name))));
        let list = folder.file(&format!("list.{}", kind.ending()), list.as_bytes());
        let (checked, others) = all(files_door().check_checksums(list).unwrap()).unwrap();
        assert!(others == 0 && checked.iter().all(|(_, sum)| *sum == Sum::Right(hash.into())), "{checked:?}");
    }
}

#[test]
fn wrong_missing_and_outside_files_are_told_apart() {
    let folder = TestFolder::new();
    folder.file("right", b"abc");
    folder.file("wrong", b"abd");
    // The kind is not known here, and Windows' own tools write such lists as UTF-16.
    let text = format!("{ABC_BLAKE3}  right\r\n{ABC}  wrong\r\n{ABC}  gone\r\n{ABC}  ../right\r\n");
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    let (sums, others) = all(files_door().check_checksums(folder.file("sums.txt", &bytes)).unwrap()).unwrap();
    assert_eq!(others, 1);
    assert_eq!(sums[0].1, Sum::Right(ABC_BLAKE3.into()));
    assert!(matches!(sums[1].1, Sum::Wrong(_)));
    assert_eq!(sums[2].1, Sum::None("not_found"));
    let other = folder.file("other.txt", b"only words");
    assert_eq!(all(files_door().check_checksums(other).unwrap()), Err("no_checksums"));
}

#[test]
fn files_of_several_folders_are_named_from_the_folder_above_them() {
    let folder = TestFolder::new();
    let files = vec![folder.file(r"sub\a.txt", b"abc"), folder.file("a.txt", b"abc")];
    let (sums, _) = all(files_door().make_checksums(files, HashKind::Sha256).unwrap()).unwrap();
    assert_eq!(sums.iter().map(|(name, _)| &**name).collect::<Vec<_>>(), [r"sub\a.txt", "a.txt"]);
}
