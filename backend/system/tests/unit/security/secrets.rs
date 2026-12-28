use super::*;

#[test]
fn an_entry_is_saved_replaced_and_forgotten() {
    // Its own name, so that no other entry of this user is touched.
    let name = format!("Foldlark-test-{}", std::process::id());
    assert_eq!(read(&name).unwrap(), None);
    save(&name, "first", false).unwrap();
    save(&name, "pässwörd ☂", false).unwrap();
    assert_eq!(read(&name).unwrap().as_deref(), Some("pässwörd ☂"));
    save(&name, "", false).unwrap();
    assert_eq!(read(&name).unwrap().as_deref(), Some(""));
    forget(&name).unwrap();
    forget(&name).unwrap();
    assert_eq!(read(&name).unwrap(), None);
    assert!(save(&name, &"x".repeat(5000), false).is_err());
}

#[test]
fn all_entries_of_one_start_go() {
    let name = |end: &str| format!("Foldlark-test-all-{}{end}", std::process::id());
    for end in [":1", ":2", "-other"] {
        save(&name(end), "secret", false).unwrap();
    }
    forget_all(&name(":")).unwrap();
    forget_all(&name(":")).unwrap();
    assert_eq!([":1", ":2"].map(|end| read(&name(end)).unwrap()), [None, None]);
    assert_eq!(read(&name("-other")).unwrap().as_deref(), Some("secret"));
    forget(&name("-other")).unwrap();
}
