use super::*;

#[test]
fn only_five_files_are_kept() {
    let folder = std::env::temp_dir().join(format!("log-roll-{}", std::process::id()));
    let mut log = LogFile::open(&folder, "app").unwrap();
    let block = "x".repeat(6 * 1024 * 1024);
    for _ in 0..12 {
        log.append(&block);
    }
    let sizes: Vec<u64> =
        fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().metadata().unwrap().len()).collect();
    drop(log);
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(sizes.len(), KEEP);
    assert!(sizes.iter().all(|size| *size <= MAX_BYTES));
}
