use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

/// A key of its own for one test, removed afterwards.
pub struct TestKey(pub Key, pub String);

impl TestKey {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(r"Software\FoldlarkTest-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        Self(Key::of_user().create(&name).unwrap(), name)
    }

    /// Every key and value, one line each, to compare before and after.
    pub fn all(&self) -> String {
        let made = std::process::Command::new("reg").args(["query", &format!(r"HKCU\{}", self.1), "/s"]).output();
        String::from_utf8_lossy(&made.unwrap().stdout).into_owned()
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        Key::of_user().remove_all(&self.1).unwrap();
    }
}

#[test]
fn values_keep_their_type_and_only_empty_keys_go() {
    let key = TestKey::new();
    let number = Value { kind: windows::Win32::System::Registry::REG_DWORD, data: vec![1, 0, 0, 0] };
    assert_eq!(key.0.read(r"a\b", "n").unwrap(), None);
    key.0.write(r"a\b", "n", Some(&number)).unwrap();
    key.0.write(r"a\b", "", Some(&Value::text("ü"))).unwrap();
    assert_eq!((number.number(), Value::text("1").number()), (Some(1), None));
    assert_eq!(key.0.read(r"a\b", "n").unwrap(), Some(number));
    assert_eq!(key.0.read(r"a\b", "").unwrap(), Some(Value::text("ü")));
    key.0.remove_empty("a").unwrap();
    key.0.remove_empty(r"a\b").unwrap();
    assert!(key.0.open(r"a\b").unwrap().is_some());
    // Removing what is not there is fine.
    for name in ["n", "", "n"] {
        key.0.write(r"a\b", name, None).unwrap();
    }
    key.0.write(r"c\d", "n", None).unwrap();
    assert!(key.0.open("c").unwrap().is_none());
    key.0.remove_empty(r"a\b").unwrap();
    key.0.remove_empty("a").unwrap();
    assert!(key.0.open("a").unwrap().is_none());
}
