use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

/// A key of its own for one test, removed afterwards.
pub struct TestKey(pub Key, pub String);

impl TestKey {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(r"Software\UndofoldTest-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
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

/// Keys in a file in the temporary folder. Nothing in the registry of the user changes.
pub struct TestHive(pub Option<Key>, std::path::PathBuf);

impl TestHive {
    pub fn new() -> Self {
        use windows::Win32::System::Registry::{KEY_ALL_ACCESS, RegLoadAppKeyW};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("hive-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir(&folder).unwrap();
        let mut key = HKEY::default();
        // SAFETY: the path and `key` outlive the call.
        unsafe { RegLoadAppKeyW(&HSTRING::from(folder.join("keys").as_path()), &mut key, KEY_ALL_ACCESS.0, 0, None) }
            .ok()
            .unwrap();
        Self(Some(Key(key)), folder)
    }

    pub fn root(&self) -> &Key {
        self.0.as_ref().unwrap()
    }

    pub fn set(&self, path: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) {
        self.root().write(path, name, Some(&Value { kind, data: data.to_vec() })).unwrap();
    }
}

impl Drop for TestHive {
    fn drop(&mut self) {
        // Closing the last key lets go of the file.
        self.0 = None;
        let _ = std::fs::remove_dir_all(&self.1);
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
