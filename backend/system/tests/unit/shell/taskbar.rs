use super::*;

#[test]
fn a_list_is_made_but_not_put_on_the_taskbar() {
    let folders = vec![r"C:\".into(), r"C:\Users\a b".into(), r"\\server\share\ü".into()];
    let groups = [JumpGroup { title: "Pinned".into(), folders }, JumpGroup { title: "Empty".into(), folders: vec![] }];
    let (list, removed) = begin("Undofold.Test", &groups).unwrap();
    assert!(removed.is_empty());
    // SAFETY: the list was begun above. Leaving out the last step changes nothing on this PC.
    unsafe { list.AbortList() }.unwrap();
}

#[test]
fn a_link_leads_to_its_folder_also_to_a_drive() {
    use_com();
    for folder in [r"C:\", r"C:\Users\a b", r"\\server\share\ü"] {
        let link = link(Path::new(r"C:\app.exe"), folder.as_ref()).unwrap();
        assert_eq!(folder_of(&link).unwrap(), PathBuf::from(folder));
    }
    assert_eq!(quoted(r"D:\"), r#""D:\\""#);
}

#[test]
fn without_a_window_there_is_nothing_to_show_progress_on() {
    assert!(own_windows().is_empty());
    assert_eq!(show_progress(TaskbarProgress::Part(500)), Ok(()));
}
