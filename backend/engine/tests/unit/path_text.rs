use super::*;

fn text(path: &Path, style: PathStyle, from: Option<&Path>) -> Result<String, &'static str> {
    let job = Shell.path_text(vec![path.to_owned()], style, from.map(Path::to_owned)).unwrap();
    job.next_blocking().unwrap()
}

#[test]
fn a_relative_path_starts_in_the_project_or_where_the_caller_says() {
    let root = std::env::temp_dir().join(format!("explorer-path-text-{}", std::process::id()));
    std::fs::create_dir_all(root.join("project/.git")).unwrap();
    std::fs::create_dir_all(root.join("project/src/deep")).unwrap();
    let file = root.join(r"project\src\deep\a.rs");
    let found = text(&file, PathStyle::Relative, None);
    let given = text(&file, PathStyle::Relative, Some(&root.join("other")));
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(found.as_deref(), Ok(r"src\deep\a.rs"));
    assert_eq!(given.as_deref(), Ok(r"..\project\src\deep\a.rs"));
}

#[test]
fn a_file_of_this_pc_has_no_network_path() {
    assert_eq!(text(Path::new(r"C:\Windows"), PathStyle::Network, None), Err("no_network_path"));
    assert_eq!(text(Path::new(r"\\s\t\a"), PathStyle::Network, None).as_deref(), Ok(r"\\s\t\a"));
}
