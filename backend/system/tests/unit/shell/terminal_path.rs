use windows::Win32::System::Registry::{REG_DWORD, REG_EXPAND_SZ, REG_SZ};

use super::{super::registry::tests::TestKey, *};

const OURS: &str = r"C:\Users\a b\Programs\Foldlark";

/// The list after adding our folder, and again after removing it.
fn added_and_removed(before: Option<Value>) -> [Option<Value>; 2] {
    let root = TestKey::new();
    root.0.write(ENVIRONMENT, "TEMP", Some(&Value::text("other"))).unwrap();
    root.0.write(ENVIRONMENT, PATH, before.as_ref()).unwrap();
    let now = || root.0.read(ENVIRONMENT, PATH).unwrap();
    add(&root.0, Path::new(OURS)).unwrap();
    assert!(has(&root.0, Path::new(OURS)).unwrap());
    let added = now();
    // A second time changes nothing.
    add(&root.0, Path::new(&format!(r"{}\", OURS.to_uppercase()))).unwrap();
    assert_eq!(now(), added);
    remove(&root.0, Path::new(OURS)).unwrap();
    assert!(!has(&root.0, Path::new(OURS)).unwrap());
    remove(&root.0, Path::new(OURS)).unwrap();
    assert_eq!(root.0.read(ENVIRONMENT, "TEMP").unwrap(), Some(Value::text("other")));
    [added, now()]
}

#[test]
fn only_our_folder_comes_and_goes() {
    let text = r"%USERPROFILE%\bin;;C:\Ü;C:\Foldlark Tools;";
    for before in [Value::text(text), Value::expandable(text)] {
        let [added, removed] = added_and_removed(Some(before.clone()));
        assert_eq!(added, Some(before.with_text(&format!("{text};{OURS}"))));
        assert_eq!(removed, Some(before));
    }
    // Longer than setx and old programs can write.
    let long = Value::expandable(&vec![r"C:\some\folder"; 1000].join(";"));
    assert_eq!(added_and_removed(Some(long.clone()))[1], Some(long));
}

#[test]
fn without_a_list_one_is_made_and_goes_again() {
    assert_eq!(added_and_removed(None), [Some(Value::expandable(OURS)), None]);
}

#[test]
fn an_entry_the_user_wrote_counts_too() {
    let root = TestKey::new();
    let quoted = Value { kind: REG_EXPAND_SZ, ..Value::text(&format!("C:\\a;\"{}\\\" ;C:\\b", OURS.to_lowercase())) };
    root.0.write(ENVIRONMENT, PATH, Some(&quoted)).unwrap();
    add(&root.0, Path::new(OURS)).unwrap();
    assert_eq!(root.0.read(ENVIRONMENT, PATH).unwrap(), Some(quoted));
    remove(&root.0, Path::new(OURS)).unwrap();
    assert_eq!(root.0.read(ENVIRONMENT, PATH).unwrap(), Some(Value::expandable(r"C:\a;C:\b")));
}

#[test]
fn what_makes_no_sense_is_left_alone() {
    let root = TestKey::new();
    let half = Value { kind: REG_SZ, data: vec![0x00, 0xD8, 0x41, 0x00, 0, 0] };
    for odd in [Value { kind: REG_DWORD, data: vec![1, 0, 0, 0] }, half] {
        root.0.write(ENVIRONMENT, PATH, Some(&odd)).unwrap();
        assert!(add(&root.0, Path::new(OURS)).is_err());
        assert!(remove(&root.0, Path::new(OURS)).is_err());
        assert_eq!(root.0.read(ENVIRONMENT, PATH).unwrap(), Some(odd));
    }
    for folder in [r"C:\a;b", "Foldlark"] {
        assert!(add(&root.0, Path::new(folder)).is_err());
    }
}
