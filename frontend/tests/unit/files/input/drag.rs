use super::*;

#[test]
fn keys_and_drives_choose_what_a_drop_does() {
    let file = [ItemPath::from(r"C:\one\a.txt")];
    let drop = |to: &str, keys, is_ours| how(&file, Path::new(to), keys, is_ours);
    let none = Modifiers::default();
    assert_eq!(drop(r"c:\two", none, true), Ok(How::Move));
    assert_eq!(drop(r"D:\two", none, true), Ok(How::Copy));
    assert_eq!(drop(r"C:\two", none, false), Ok(How::Copy));
    // A server is another drive.
    assert_eq!(drop(r"\\.\@Office\two", none, true), Ok(How::Copy));
    let there = [ItemPath::from(r"\\.\@Office\one\a.txt")];
    assert_eq!(how(&there, Path::new(r"\\.\@Office\two"), none, true), Ok(How::Move));
    assert_eq!(how(&there, Path::new(r"\\.\@Home\two"), none, true), Ok(How::Copy));
    assert_eq!(drop(r"C:\two", Modifiers::control(), true), Ok(How::Copy));
    assert_eq!(drop(r"D:\two", Modifiers::shift(), true), Ok(How::Move));
    assert_eq!(drop(r"C:\two", Modifiers::alt(), true), Ok(How::Link));
}

#[test]
fn a_folder_cannot_go_into_itself_or_its_child() {
    let folder = [ItemPath::from(r"C:\one")];
    for to in [r"C:\one", r"C:\one\two"] {
        assert_eq!(how(&folder, Path::new(to), Modifiers::shift(), true), Err("files.drop.into_itself"));
    }
}
