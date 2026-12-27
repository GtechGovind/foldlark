use super::*;

#[test]
fn text_files_have_an_app_with_a_name() {
    let apps = apps_for(Path::new("notes.txt")).unwrap();
    assert!(!apps.is_empty());
    assert!(apps.iter().all(|app| !app.name.is_empty() && !app.id.is_empty()));
}

#[test]
fn a_file_without_an_ending_has_no_list() {
    assert_eq!(apps_for(Path::new("LICENSE")), Err(ShellError::NoApp));
}
