use super::super::{
    Restore, Signals, Work, restore,
    tests::{Temp, done, reasons, run_all},
};
use super::*;

/// Removes our one test file from the bin when the test fails halfway.
struct Recycled(PathBuf);

impl Recycled {
    /// Windows' small note beside the file, which says where it came from.
    fn note(&self) -> PathBuf {
        self.0.with_file_name(self.0.file_name().unwrap().to_str().unwrap().replacen("$R", "$I", 1))
    }
}

impl Drop for Recycled {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let _ = fs::remove_file(self.note());
    }
}

/// The only test that uses the Recycle Bin: one file made here, restored and then removed.
#[test]
fn a_recycled_file_is_listed_and_comes_back_without_replacing() {
    let temp = Temp::new();
    let file = temp.file("folder/recycled by a test.txt", "precious");
    // Larger than any bin, but it takes no room on the disk.
    let huge = temp.file("huge.bin", "");
    let sparse = std::process::Command::new("fsutil").args(["sparse", "setflag"]).arg(&huge).status().unwrap();
    assert!(sparse.success());
    fs::File::options().write(true).open(&huge).unwrap().set_len(8 << 40).unwrap();

    let outcomes = run_all(Work::Recycle(&[huge.clone(), file.clone()]));
    assert_eq!(reasons(&outcomes), [Some(OperationError::NoRecycleBin), None]);
    assert!(huge.exists());
    let in_bin = outcomes[1].now_at.clone().unwrap();
    let recycled = Recycled(in_bin.clone());
    assert!(recycled.note().exists());
    assert!(!file.exists());

    let mut listed = Vec::new();
    list_recycle_bin(&|| false, &mut |batch| listed.extend(batch.into_iter().filter(|item| item.in_bin == in_bin)))
        .unwrap();
    // The other items belong to the owner, so nothing here may print them.
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].original, file);
    assert_eq!(listed[0].item.name, "recycled by a test.txt");
    assert_eq!((listed[0].item.kind, listed[0].item.size), (ItemKind::File, 8));
    assert!(listed[0].deleted.unwrap().elapsed().unwrap() < Duration::from_secs(60));

    let back = [Restore { in_bin: in_bin.clone(), to: file.clone() }];
    fs::write(&file, "newer").unwrap();
    let refused = restore(&back, Signals { stopped: &|| false, paused: &|| false }, &mut |_| {}).unwrap();
    assert_eq!(reasons(&refused), [Some(OperationError::AlreadyExists)]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "newer");

    // Also when its folder is gone.
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
    assert_eq!(restore(&back, Signals { stopped: &|| false, paused: &|| false }, &mut |_| {}).unwrap(), [done(&file)]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "precious");
    assert!(!in_bin.exists());
    assert!(!recycled.note().exists());
}

#[test]
fn network_places_have_no_recycle_bin() {
    assert!(!has_recycle_bin(Path::new(r"\\no-such-server\share\a.txt")));
    assert!(has_recycle_bin(&std::env::temp_dir()));
}
