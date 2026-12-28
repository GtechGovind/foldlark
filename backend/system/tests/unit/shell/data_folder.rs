use std::fs;

use super::*;

#[test]
fn a_copy_has_one_name_and_never_a_long_one() {
    assert_eq!(copy_name(Path::new(r"E:\Tools\Foldlark data")), copy_name(Path::new(r"e:\tools\foldlark DATA")));
    let long = copy_name(&Path::new(r"E:\").join("ü".repeat(400)).join("one"));
    assert_eq!((long.chars().count(), long.ends_with("-one")), (MOST_LETTERS, true));
}

#[test]
fn only_a_folder_beside_the_program_turns_it_on() {
    let folder = env::temp_dir().join(format!("data-folder-{}", std::process::id()));
    let (program, data) = (folder.join("Foldlark.exe"), folder.join(BESIDE));
    fs::create_dir(&folder).unwrap();
    assert_eq!(folder_beside(&program), None);
    fs::write(&data, "a file").unwrap();
    let with_file = folder_beside(&program);
    fs::remove_file(&data).unwrap();
    fs::create_dir(&data).unwrap();
    let with_folder = folder_beside(&program);
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!((with_file, with_folder), (None, Some(data)));
}
