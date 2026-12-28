use super::{super::registry::tests::TestKey, *};

/// Only in a key of the test, never where Windows looks.
#[test]
fn the_choice_is_added_and_taken_out_without_a_trace() {
    let root = TestKey::new();
    let program = Path::new(r"C:\some folder\Foldlark\Foldlark.exe");
    let other = Value::text("");
    root.0.write(&event_key(EVENTS[0]), "OtherApp", Some(&other)).unwrap();
    root.0.write(&event_key(EVENTS[1]), "OtherApp", Some(&other)).unwrap();
    root.0.write(&event_key(EVENTS[2]), "OtherApp", Some(&other)).unwrap();
    root.0.create(&format!(r"{PLACE}\Handlers")).unwrap();
    let before = root.all();
    assert!(!is_on(&root.0, program).unwrap());
    for _ in 0..2 {
        turn_on(&root.0, program, "Import photos").unwrap();
        assert!(is_on(&root.0, program).unwrap());
        assert!(!is_on(&root.0, Path::new("other.exe")).unwrap());
    }
    let command = root.0.read(&handler(), "InitCmdLine").unwrap().and_then(|value| value.as_text());
    assert_eq!(command.as_deref(), Some(r#""C:\some folder\Foldlark\Foldlark.exe" --import"#));
    for event in EVENTS {
        assert!(root.0.read(&event_key(event), NAME).unwrap().is_some());
    }
    for _ in 0..2 {
        turn_off(&root.0).unwrap();
        assert_eq!(root.all(), before);
    }
}

#[test]
fn the_script_takes_it_out_without_the_app() {
    let root = TestKey::new();
    turn_on(&root.0, Path::new(r"C:\Foldlark.exe"), "Import").unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\installer\give-back.cmd");
    let place = format!(r"HKCU\{}", root.1);
    assert!(std::process::Command::new(&script).arg(place).status().unwrap().success());
    assert!(!root.all().contains(NAME) && !root.all().contains("Foldlark.exe"), "{}", root.all());
}
