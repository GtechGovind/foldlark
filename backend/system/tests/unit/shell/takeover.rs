use super::{super::registry::tests::TestKey, *};
use std::path::PathBuf;

/// A program file that exists.
fn program() -> PathBuf {
    std::env::current_exe().unwrap()
}

fn class(root: &TestKey, key: &str, name: &str, text: &str) {
    root.0.write(&format!(r"{CLASSES}\{key}"), name, Some(&Value::text(text))).unwrap();
}

fn read(root: &TestKey, key: &str, name: &str) -> Option<Value> {
    root.0.read(&format!(r"{CLASSES}\{key}"), name).unwrap()
}

#[test]
fn a_clean_registry_is_clean_again() {
    let root = TestKey::new();
    let before = root.all();
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::Off);
    for _ in 0..2 {
        take_over(&root.0, &program()).unwrap();
        assert_eq!(state(&root.0, &program()).unwrap(), Takeover::On);
    }
    let command = Value::text(&format!("\"{}\" \"%1\"", program().display()));
    assert_eq!(read(&root, r"Directory\shell\open\command", ""), Some(command));
    assert_eq!(read(&root, r"Drive\shell", ""), Some(Value::text("open")));
    give_back(&root.0, &program()).unwrap();
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::Off);
    // `Software\Classes` was made by the test and is not ours to remove.
    root.0.remove_empty(CLASSES).unwrap();
    root.0.remove_empty("Software").unwrap();
    assert_eq!(root.all(), before);
    // Again, with nothing to give back.
    give_back(&root.0, &program()).unwrap();
}

/// Special places are plain folders for Windows. If we took those, they would come back to us for ever.
#[test]
fn special_places_stay_with_file_explorer() {
    let root = TestKey::new();
    take_over(&root.0, &program()).unwrap();
    assert!(!root.all().contains(r"\Classes\Folder"));
    assert!(ways(&program()).iter().flat_map(|way| &way.0).all(|(key, ..)| !key.starts_with("Folder")));
}

/// As another file manager leaves it, with values of ours, of its own and empty keys.
fn other_manager(root: &TestKey) {
    class(root, r"Directory\shell", "", "openinother");
    class(root, r"Directory\shell\openinother\command", "", "other.exe");
    class(root, r"Directory\shell\open\command", "", "other.exe \"%1\"");
    class(root, r"Directory\shell\open", "Icon", "other.ico");
    class(root, WIN_E, "", "other.exe");
    class(root, WIN_E, "DelegateExecute", "");
    root.0.create(&format!(r"{CLASSES}\Drive\shell\explore")).unwrap();
}

#[test]
fn another_file_manager_gets_its_values_back() {
    let root = TestKey::new();
    other_manager(&root);
    let before = root.all();
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::Off);
    take_over(&root.0, &program()).unwrap();
    take_over(&root.0, &program()).unwrap();
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::On);
    give_back(&root.0, &program()).unwrap();
    assert_eq!(root.all(), before);
}

#[test]
fn what_another_program_changed_after_us_stays() {
    let root = TestKey::new();
    class(&root, WIN_E, "", "first.exe");
    take_over(&root.0, &program()).unwrap();
    class(&root, WIN_E, "", "later.exe");
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::Broken);
    // Taking over again must remember the later one.
    take_over(&root.0, &program()).unwrap();
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::On);
    give_back(&root.0, &program()).unwrap();
    assert_eq!(read(&root, WIN_E, ""), Some(Value::text("later.exe")));
    take_over(&root.0, &program()).unwrap();
    class(&root, WIN_E, "", "last.exe");
    give_back(&root.0, &program()).unwrap();
    assert_eq!(read(&root, WIN_E, ""), Some(Value::text("last.exe")));
    // The empty value belongs to the command of the other program now.
    assert_eq!(read(&root, WIN_E, "DelegateExecute"), Some(Value::text("")));
    assert_eq!(read(&root, r"Drive\shell", ""), None);
}

#[test]
fn another_program_that_takes_everything_is_noticed_and_keeps_it() {
    let root = TestKey::new();
    take_over(&root.0, &program()).unwrap();
    for way in ways(&program()) {
        class(&root, &way.0[0].0, "", "other.exe");
    }
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::Broken);
    give_back(&root.0, &program()).unwrap();
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::Off);
    assert_eq!(read(&root, WIN_E, ""), Some(Value::text("other.exe")));
}

#[test]
fn a_stop_right_after_the_notes_is_noticed() {
    let root = TestKey::new();
    save(&root.0, &ways(&program())).unwrap();
    assert_eq!(state(&root.0, &program()).unwrap(), Takeover::Broken);
}

#[test]
fn a_missing_part_or_program_is_broken() {
    let root = TestKey::new();
    let gone = std::env::temp_dir().join(r"no-such-folder-7f3a\Undofold.exe");
    take_over(&root.0, &gone).unwrap();
    assert_eq!(state(&root.0, &gone).unwrap(), Takeover::Broken);
    give_back(&root.0, &gone).unwrap();
    assert_eq!(state(&root.0, &gone).unwrap(), Takeover::Off);
    for lost in [r"Drive\shell", r"Drive\shell\open\command"] {
        take_over(&root.0, &program()).unwrap();
        root.0.write(&format!(r"{CLASSES}\{lost}"), "", None).unwrap();
        assert_eq!(state(&root.0, &program()).unwrap(), Takeover::Broken, "{lost}");
    }
}

#[test]
fn the_script_gives_back_without_the_app() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\installer\give-back.cmd");
    let run = |root: &TestKey| {
        let place = format!(r"HKCU\{}", root.1);
        assert!(std::process::Command::new(&script).arg(place).status().unwrap().success());
    };
    // The script knows our program by its name.
    let program = Path::new(r"C:\some folder\Undofold\Undofold.exe");
    let root = TestKey::new();
    other_manager(&root);
    root.0.create(OWN).unwrap();
    let before = root.all();
    take_over(&root.0, program).unwrap();
    run(&root);
    assert_eq!(root.all(), before);
    // Without anything before, no way of ours is left.
    let root = TestKey::new();
    take_over(&root.0, program).unwrap();
    run(&root);
    assert_eq!(state(&root.0, program).unwrap(), Takeover::Off);
    assert!(!root.all().contains("Undofold.exe") && !root.all().contains("open"), "{}", root.all());
}
