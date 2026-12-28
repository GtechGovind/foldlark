use super::*;

#[test]
fn folders_are_used_once_and_only_when_they_are_whole_paths() {
    let folders = [r"C:\Work\Old", r"C:\Work", "Work", "", r"c:\work", r"D:\Notes"].map(String::from);
    assert_eq!(usable(&folders), [Path::new(r"C:\Work"), Path::new(r"D:\Notes")]);
}

#[test]
fn without_a_folder_it_stays_off_and_old_words_go() {
    let data = std::env::temp_dir().join(format!("engine-text-index-{}", std::process::id()));
    fs::create_dir_all(data.join("text-index")).unwrap();
    fs::write(data.join("text-index/words.db"), "12345").unwrap();
    let index = TextIndex::new(Arc::new(Plugin::at(PathBuf::new(), Vec::new())), data.as_path().into());
    let finish = || join(lock(&index.now).last.take());
    index.follow(false, &[]);
    finish();
    assert_eq!(index.info(), TextIndexInfo { state: TextIndexState::Off, files: 0, disk: 5 });
    index.follow(true, &[]);
    finish();
    assert_eq!((index.info().state, index.info().disk), (TextIndexState::Off, 0));
    assert!(!data.join("text-index").exists());
    assert_eq!(index.known(), Default::default());
    let _ = fs::remove_dir_all(data);
}
