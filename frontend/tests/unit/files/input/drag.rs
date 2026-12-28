use super::*;

#[test]
fn keys_and_drives_choose_what_a_drop_does() {
    let file = [ItemPath::from(r"C:\one\a.txt")];
    let drop = |to: &str, keys, is_ours| {
        how(&file, Path::new(to), keys, if is_ours { Origin::Ours } else { Origin::OtherApp })
    };
    let none = Modifiers::default();
    assert_eq!(drop(r"c:\two", none, true), Ok(How::Move));
    assert_eq!(drop(r"D:\two", none, true), Ok(How::Copy));
    assert_eq!(drop(r"C:\two", none, false), Ok(How::Copy));
    // A server is another drive.
    assert_eq!(drop(r"\\.\@Office\two", none, true), Ok(How::Copy));
    let there = [ItemPath::from(r"\\.\@Office\one\a.txt")];
    assert_eq!(how(&there, Path::new(r"\\.\@Office\two"), none, Origin::Ours), Ok(How::Move));
    assert_eq!(how(&there, Path::new(r"\\.\@Home\two"), none, Origin::Ours), Ok(How::Copy));
    assert_eq!(drop(r"C:\two", Modifiers::control(), true), Ok(How::Copy));
    assert_eq!(drop(r"D:\two", Modifiers::shift(), true), Ok(How::Move));
    assert_eq!(drop(r"C:\two", Modifiers::alt(), true), Ok(How::Link));
    for to in [r"\\.\@Office\two", r"C:\old.zip"] {
        assert_eq!(drop(to, Modifiers::alt(), true), Err("files.drop.no_link"));
    }
    assert_eq!(how(&there, Path::new(r"C:\two"), Modifiers::alt(), Origin::Ours), Err("files.drop.no_link"));
}

#[test]
fn a_folder_cannot_go_into_itself_or_its_child() {
    let folder = [ItemPath::from(r"C:\one")];
    for to in [r"C:\one", r"C:\one\two"] {
        assert_eq!(how(&folder, Path::new(to), Modifiers::shift(), Origin::Ours), Err("files.drop.into_itself"));
    }
}

#[test]
fn files_of_an_archive_are_only_copied() {
    let file = [ItemPath::from(r"C:\old.zip\letters\one.txt")];
    for keys in [Modifiers::default(), Modifiers::shift(), Modifiers::alt()] {
        assert_eq!(how(&file, Path::new(r"C:\new"), keys, Origin::Archive), Ok(How::Copy));
    }
    // Letting go where the drag began must not make a second copy.
    let same = how(&file, Path::new(r"C:\old.zip\letters"), Modifiers::default(), Origin::Archive);
    assert_eq!(same, Err("files.drop.already_here"));
}

#[test]
fn files_go_into_an_archive_as_copies_unless_asked() {
    let file = [ItemPath::from(r"C:\one.txt")];
    let into = |keys| how(&file, Path::new(r"C:\old.zip"), keys, Origin::Ours);
    assert_eq!(into(Modifiers::default()), Ok(How::Copy));
    assert_eq!(into(Modifiers::shift()), Ok(How::Move));
}
