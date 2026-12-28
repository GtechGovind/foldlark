use super::*;

#[test]
fn a_folder_with_a_longer_name_is_another_one() {
    let is = |path: &str, folder: &str| is_within(Path::new(path), Path::new(folder));
    assert!(is(r"C:\Work\a.txt", r"c:\work") && is(r"C:\Work", r"C:\Work\") && is(r"C:\a", r"C:\"));
    assert!(!is(r"C:\Workshop\a.txt", r"C:\Work") && !is(r"C:\Wor", r"C:\Work") && !is(r"D:\Work", r"C:\"));
}
