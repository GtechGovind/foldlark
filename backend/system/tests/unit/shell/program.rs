use super::{super::registry::tests::TestKey, *};
use std::os::windows::fs::OpenOptionsExt;
use std::time::{Duration, SystemTime};

/// A folder of its own for one test, removed afterwards.
struct Temp(crate::free_folder::FreeFolder);

impl Temp {
    fn new(name: &str) -> Self {
        let folder = crate::free_folder::free_folder(&format!("explorer-program-{name}"));
        Self(folder)
    }

    fn file(&self, name: &str, text: &str, age: u64) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        let made = SystemTime::now() - Duration::from_secs(age);
        fs::File::options().write(true).open(&path).unwrap().set_modified(made).unwrap();
        path
    }
}

#[test]
fn a_newer_program_replaces_the_copy_and_an_older_one_does_not() {
    let temp = Temp::new("newer");
    let (old, new) = (temp.file("old.exe", "old", 100), temp.file("new.exe", "new", 50));
    let to = temp.0.join(r"Programs\Undofold\Undofold.exe");
    for (from, text) in [(&old, "old"), (&new, "new"), (&old, "new"), (&to, "new")] {
        install(from, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), text);
    }
    let folder = to.parent().unwrap();
    assert_eq!(fs::read_dir(folder).unwrap().count(), 2);
    // What the installer made is not ours to remove.
    fs::write(folder.join(UNINSTALLER), "").unwrap();
    uninstall(&to);
    assert!(to.exists());
    fs::remove_file(folder.join(UNINSTALLER)).unwrap();
    uninstall(&to);
    assert!(!folder.exists());
    uninstall(&to);
}

#[test]
fn plugins_come_and_go_with_the_program() {
    let temp = Temp::new("plugins");
    let to = temp.0.join(r"Programs\Undofold.exe");
    let names = |folder: &Path| {
        let mut names: Vec<_> =
            fs::read_dir(folder).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    for name in ["undofold-a.exe", "undofold.com", "undofold.pdb", "undofold-a.pdb", "other.exe", "other.com"] {
        temp.file(name, "1", 100);
    }
    install(&temp.file("undofold.exe", "1", 100), &to).unwrap();
    let folder = to.parent().unwrap();
    assert_eq!(names(folder), [WAY_BACK, "Undofold.exe", "undofold-a.exe", "undofold.com"]);
    // A newer version brings another one.
    temp.file("undofold-a.exe", "2", 0);
    temp.file("undofold-b.exe", "2", 0);
    install(&temp.file("undofold.exe", "2", 0), &to).unwrap();
    assert_eq!(names(folder), [WAY_BACK, "Undofold.exe", "undofold-a.exe", "undofold-b.exe", "undofold.com"]);
    assert_eq!(fs::read_to_string(folder.join("undofold-a.exe")).unwrap(), "2");
    uninstall(&to);
    assert!(!folder.exists());
}

#[test]
fn when_a_plugin_cannot_be_copied_the_next_time_tries_again() {
    let temp = Temp::new("halfway");
    let to = temp.0.join(r"Programs\Undofold.exe");
    install(&temp.file("undofold.exe", "1", 100), &to).unwrap();
    let new = temp.file("undofold.exe", "2", 50);
    // Nothing can be copied from a file that somebody holds alone.
    let plugin = temp.file("undofold-a.exe", "2", 50);
    let held = fs::File::options().read(true).share_mode(0).open(&plugin).unwrap();
    assert!(install(&new, &to).is_err());
    assert_eq!(fs::read_to_string(&to).unwrap(), "1");
    drop(held);
    install(&new, &to).unwrap();
    assert_eq!(fs::read_to_string(&to).unwrap(), "2");
    assert!(to.with_file_name("undofold-a.exe").exists());
}

#[test]
fn a_program_that_runs_is_replaced_too() {
    let temp = Temp::new("running");
    let to = temp.0.join(r"app\Undofold.exe");
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    let small = temp.0.join("small.exe");
    fs::copy(system.join("PING.EXE"), &small).unwrap();
    install(&small, &to).unwrap();
    let mut running = std::process::Command::new(&to)
        .args(["-n", "30", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let new = temp.file("new.exe", "new", 0);
    let result = install(&new, &to);
    let text = fs::read_to_string(&to);
    running.kill().unwrap();
    running.wait().unwrap();
    result.unwrap();
    assert_eq!(text.unwrap(), "new");
    // The next time removes what still ran.
    install(&temp.file("newest.exe", "newest", 0), &to).unwrap();
    assert_eq!(fs::read_dir(to.parent().unwrap()).unwrap().count(), 2);
}

#[test]
fn starting_with_windows_changes_only_our_own_value() {
    let root = TestKey::new();
    let program = Path::new(r"C:\a b\Undofold.exe");
    root.0.write(RUN, "Other", Some(&Value::text("other.exe"))).unwrap();
    let before = root.all();
    start_with_windows(&root.0, program, true).unwrap();
    assert!(starts_with_windows(&root.0, program).unwrap());
    assert_eq!(root.0.read(RUN, NAME).unwrap(), Some(Value::text(r#""C:\a b\Undofold.exe" --background"#)));
    start_with_windows(&root.0, program, false).unwrap();
    assert_eq!(root.all(), before);
    // Someone else's value with our name stays.
    root.0.write(RUN, NAME, Some(&Value::text("mine.exe"))).unwrap();
    start_with_windows(&root.0, program, false).unwrap();
    assert_eq!(root.0.read(RUN, NAME).unwrap(), Some(Value::text("mine.exe")));
}
