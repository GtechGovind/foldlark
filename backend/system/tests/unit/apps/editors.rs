use super::*;

#[test]
fn every_editor_has_its_own_name_and_a_program_below_a_folder_of_windows() {
    for (at, known) in KNOWN.iter().enumerate() {
        assert!(KNOWN[at + 1..].iter().all(|other| other.editor.id != known.editor.id), "{}", known.editor.id);
        assert!(!known.places.is_empty());
        for (_, place) in known.places {
            assert!(place.ends_with(".exe") && !place.contains("..") && Path::new(place).is_relative(), "{place}");
        }
    }
}

#[test]
fn an_editor_is_found_where_it_is_installed() {
    let folder = std::env::temp_dir().join(format!("editors-{}", std::process::id()));
    let program = folder.join(KNOWN[0].places[1].1);
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    let find = || program_in(&KNOWN[0], &|_| Some(folder.clone()));
    assert_eq!(find(), None);
    std::fs::write(&program, "").unwrap();
    assert_eq!(find(), Some(program.clone()));
    assert_eq!(program_in(&KNOWN[0], &|_| None), None);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn only_known_editors_are_used() {
    // Notepad comes with Windows.
    assert_eq!(editor_for("notepad", false).unwrap().0.id, "notepad");
    let usual = editor_for("", false).unwrap().0;
    assert_eq!(editors().first(), Some(&usual));
    assert_eq!(editor_for(r"\\elsewhere\share\bad.exe", false).unwrap().0, usual);
    // Notepad cannot show a folder.
    assert!(editor_for("notepad", true).is_none_or(|(editor, _)| editor.opens_folders));
}
