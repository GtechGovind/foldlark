use super::*;

#[test]
fn only_verbs_windows_has_are_offered() {
    // These come with Windows itself. Nothing is started.
    assert!(offered_verbs(Path::new("picture.jpg")).contains(&Verb::SetAsWallpaper));
    assert!(offered_verbs(&std::env::temp_dir()).contains(&Verb::PinToHome));
    assert!(!offered_verbs(Path::new("notes.txt")).contains(&Verb::SetAsWallpaper));
    let of_programs = offered_verbs(Path::new("program.exe"));
    assert!(of_programs.contains(&Verb::RunAsAdmin) && of_programs.contains(&Verb::RunAsUser));
    assert!(!offered_verbs(Path::new("notes.txt")).contains(&Verb::RunAsAdmin));
    assert_eq!(offered_verbs(Path::new("a.no-such-type-7f3a")), []);
    assert_eq!(offered_verbs(Path::new("no ending")), []);
}

#[test]
fn a_missing_file_is_not_given_to_windows() {
    let missing = std::env::temp_dir().join("no-such-file-7f3a.txt");
    assert_eq!(open(&missing), Err(ShellError::NotFound));
    assert_eq!(run_verb(&missing, Verb::Print), Err(ShellError::NotFound));
}
