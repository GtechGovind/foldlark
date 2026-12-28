use super::*;
use crate::folders::test_folder::TestFolder;

#[test]
fn a_crash_between_the_steps_is_cleared_up() {
    let folder = TestFolder::new();
    let path = folder.0.join("song.mp3");
    // Before the original had moved.
    fs::write(&path, "old").unwrap();
    fs::write(folder.0.join("song.foldlark-new.mp3"), "half").unwrap();
    set_attributes(&folder.0.join("song.foldlark-new.mp3"), FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_TEMPORARY).unwrap();
    clean_up(&path);
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    // Between its two moves.
    fs::rename(&path, folder.0.join("song.foldlark-old.mp3")).unwrap();
    clean_up(&path);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    // A file of the user that only has such a name.
    fs::write(folder.0.join("song.foldlark-new.mp3"), "theirs").unwrap();
    clean_up(&path);
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2);
}
