use super::*;

#[test]
fn settings_of_git() {
    let text = "# note\n[core]\n\tbare = false\n\texcludesFile = \"~/my list\" ; mine\n[Extensions]\n objectformat = sha256\n\
                [core \"x\"]\n bare = true\n";
    assert_eq!(setting(text, "core", "bare").as_deref(), Some("false"));
    assert_eq!(setting(text, "core", "excludesfile").as_deref(), Some("~/my list"));
    assert_eq!(setting(text, "extensions", "objectFormat").as_deref(), Some("sha256"));
    assert_eq!(setting(text, "extensions", "refstorage"), None);
}

#[test]
fn other_places_are_never_visited() {
    let root = Path::new(r"\\?\C:\work\project");
    let own = |path| beside(root, path, root);
    assert_eq!(own("../main/.git/worktrees/a"), Some(r"\\?\C:\work\main\.git\worktrees\a".into()));
    assert_eq!(own("C:/work/main/.git"), Some(r"C:\work\main\.git".into()));
    for path in ["//server/share/x", r"\\server\share\x", r"\\?\UNC\server\share\x", "D:/x", r"\\.\pipe\x", "C:x"] {
        assert_eq!(own(path), None, "{path}");
    }
    // A repository on a share may only name places on the same share.
    let shared = Path::new(r"\\?\UNC\server\share\project");
    assert!(beside(shared, "../main/.git", shared).is_some());
    assert_eq!(beside(shared, "//other/share/x", shared), None);
}
