use super::*;

impl FolderView {
    pub(in crate::files) fn loaded_pictures(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.pictures.loaded.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }
}

#[test]
fn unknown_files_share_the_icon_of_their_ending() {
    let ending = |name: &str| shared_ending(&crate::files::tests::item(name));
    assert_eq!(ending("a.XYZ"), Some("xyz".into()));
    for own in ["a.exe", "a.lnk", "a.ico", "a.jpg", "folder"] {
        assert_eq!(ending(own), None);
    }
}
