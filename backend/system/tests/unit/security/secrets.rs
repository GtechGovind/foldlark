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
