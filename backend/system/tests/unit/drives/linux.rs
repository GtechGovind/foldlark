use super::*;
use crate::shell::registry::{Value, tests::TestKey};

#[test]
fn systems_come_from_the_list_of_windows() {
    let key = TestKey::new();
    let systems = [("{b}", "Ubuntu", 1), ("{a}", "debian", 1), ("{c}", "Half made", 3), ("{d}", r"..\evil", 1)];
    for (id, name, state) in systems {
        key.0.write(&format!(r"Lxss\{id}"), "DistributionName", Some(&Value::text(name))).unwrap();
        key.0.write(&format!(r"Lxss\{id}"), "State", Some(&Value::from_number(state))).unwrap();
    }
    assert_eq!(systems_below(&key.0, "Lxss"), ["debian", "Ubuntu"]);
    assert_eq!(systems_below(&key.0, "nothing"), Vec::<String>::new());
}

#[test]
fn a_change_wakes() {
    let key = TestKey::new();
    let changed = Signal::new().unwrap();
    key.0.tell_changes(&changed).unwrap();
    assert!(!changed.is_set());
    key.0.write(r"a\b", "n", Some(&Value::text("x"))).unwrap();
    assert!(changed.wait(Duration::from_secs(10)));
}

#[test]
fn watching_starts_with_what_is_there_and_ends() {
    let stop = Signal::new().unwrap();
    let mut seen = Vec::new();
    watch_linux_systems(&stop, &mut |systems| {
        seen.push(systems);
        stop.set();
    });
    assert_eq!(seen, [linux_systems()]);
}

#[test]
fn paths_are_as_linux_knows_them() {
    let path = |path: &str| linux_path(Path::new(path));
    let is = |inside: &str| Some(("Ubuntu".to_owned(), inside.to_owned()));
    assert_eq!(path(r"\\wsl.localhost\Ubuntu\home\anna"), is("/home/anna"));
    assert_eq!(path(r"\\WSL$\Ubuntu\"), is("/"));
    assert_eq!(path(r"\\?\UNC\wsl.localhost\Ubuntu\a b"), is("/a b"));
    // Windows cannot have a colon in a name.
    assert_eq!(path("\\\\wsl.localhost\\Ubuntu\\a\u{F03A}b"), is("/a:b"));
    assert_eq!(path(r"\\server\share\x"), None);
    assert_eq!(path(r"C:\x"), None);
    assert_eq!(linux_path(&linux_root("Ubuntu")), is("/"));
}

#[test]
fn an_answer_is_read() {
    let all = Permissions { mode: 0o4755, owner: Some("root".into()), group: Some("root".into()) };
    assert_eq!(read_answer("4755 root root\n"), Some(all));
    assert_eq!(read_answer("644 UNKNOWN UNKNOWN"), Some(Permissions { mode: 0o644, owner: None, group: None }));
    assert_eq!(read_answer("stat: not found"), None);
    assert_eq!(read_answer(""), None);
    assert_eq!(linux_permissions(Path::new(r"C:\x")).unwrap(), None);
}

#[test]
fn a_linux_path_is_in_the_folder_windows_shows_for_its_system() {
    assert_eq!(folder_in("Debian", "/home/a"), PathBuf::from(r"\\wsl.localhost\Debian\home\a"));
    assert_eq!(folder_in("Debian", "/"), PathBuf::from(r"\\wsl.localhost\Debian\"));
    if linux_systems().is_empty() {
        assert_eq!(default_linux_folder("/home"), None);
    }
}
