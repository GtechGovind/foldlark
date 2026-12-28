use super::*;
use backend_core::{
    home::{Never, Use, UseAction},
    navigation::Tool,
};
use std::time::Duration;

struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let path = env::temp_dir().join(format!("places-test-{test}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Test {
    archives: Archives,
    places: Places,
}

impl Test {
    fn new(data: &Path) -> Self {
        let archives = Archives::new(data);
        Self { places: Places::new(&Shared::new(data), &archives), archives }
    }

    fn go(&self, text: &str, here: Option<&Path>) -> Target {
        target(text, here, &|path| find(path, &self.archives, &Cancel::default()))
    }
}

fn names(offered: Vec<Offered>) -> Vec<String> {
    offered.into_iter().map(|one| one.name).collect()
}

#[test]
fn a_typed_text_leads_to_a_place() {
    let folder = Folder::new("find");
    fs::create_dir(folder.0.join("sub")).unwrap();
    fs::write(folder.0.join("cmd"), "x").unwrap();
    let test = Test::new(&folder.0);
    let go = |text: &str| test.go(text, Some(&folder.0));
    assert_eq!(go(&format!("\"{}\"", folder.0.display())), Target::Folder(folder.0.clone()));
    assert_eq!(go("sub"), Target::Folder(folder.0.join("sub")));
    assert_eq!(go(r"sub\..\cmd"), Target::File(folder.0.join("cmd")));
    assert_eq!(go("nothing"), Target::Gone);
    assert_eq!(go(""), Target::NotAPlace);
    assert_eq!(test.go("sub", None), Target::NotAPlace);
    let windows = PathBuf::from(env::var("SystemRoot").unwrap());
    assert_eq!(go("%systemroot%"), Target::Folder(windows.clone()));
    assert_eq!(go(r"%SystemRoot%\System32"), Target::Folder(windows.join("System32")));
    assert_eq!(go("shell:Windows"), Target::Folder(windows));
    assert_eq!(go("shell:ControlPanelFolder"), Target::Page(Place::Tool(Tool::ControlPanel)));
    assert_eq!(go("shell:AppsFolder"), Target::Explorer("shell:AppsFolder".into()));
    assert_eq!(go("shell:MyComputerFolder"), Target::Page(Place::Tool(Tool::ThisPc)));
    assert_eq!(go("shell:nothing like this"), Target::Gone);
    assert_eq!(go("//192.168.1.1/"), Target::Folder(r"\\192.168.1.1".into()));
}

#[test]
fn the_open_folder_offers_folders_before_files() {
    let folder = Folder::new("here");
    fs::create_dir(folder.0.join("zoo")).unwrap();
    fs::write(folder.0.join("a.txt"), "x").unwrap();
    let running = Test::new(&folder.0).places.suggest(List::Here(folder.0.clone()), false).unwrap();
    assert_eq!(names(running.next_blocking().unwrap()), ["zoo", "a.txt"]);
    let running = Test::new(&folder.0).places.suggest(List::Here(folder.0.join("gone")), false).unwrap();
    assert!(running.next_blocking().unwrap().is_empty());
}

#[test]
fn only_names_of_folders_are_offered() {
    let all = [("HOME", r"C:\Users"), ("PATH", r"C:\a;C:\b"), ("CPUS", "8"), ("app", r"D:\app")];
    let offered = variables(all.into_iter().map(|(name, value)| (name.into(), value.into())));
    assert_eq!(names(offered.clone()), ["%app%", "%HOME%"]);
    assert_eq!(offered[0].text, r"%app%\");
    for wrong in ["", "=C:", "a=b", "a\0b"] {
        assert_eq!(Places::variable(wrong), None);
    }
}

#[test]
fn visited_computers_are_offered_once() {
    let visited = [r"\\quiet-nas\a", r"\\QUIET-NAS\b", r"\\?\C:\x", r"C:\y"].map(PathBuf::from);
    let offered = names(computers(&visited));
    assert_eq!(offered.iter().filter(|name| name.eq_ignore_ascii_case(r"\\quiet-nas")).count(), 1);
    assert!(!offered.iter().any(|name| name.starts_with(r"\\?")));
}

#[test]
fn visited_folders_come_most_used_first_without_the_hidden_ones() {
    let folder = Folder::new("visited");
    let shared = Shared::new(&folder.0);
    let visit = |path: &str, kind, seconds| Use {
        path: path.into(),
        kind,
        action: UseAction::Opened,
        time: SystemTime::now() - Duration::from_secs(seconds),
        app: None,
    };
    shared
        .with_store(|store| {
            for one in [
                visit(r"C:\once", ItemKind::Folder, 1),
                visit(r"C:\often", ItemKind::Folder, 9),
                visit(r"C:\often", ItemKind::Folder, 8),
                visit(r"C:\file", ItemKind::File, 1),
                visit(r"C:\secret", ItemKind::Folder, 1),
            ] {
                store.add_use(&one).unwrap();
            }
            let mut never = home_never();
            never.add(Never::Item(r"C:\secret".into()));
            store.save_home_choices(&[], &never).unwrap();
        })
        .unwrap();
    let running = Places::new(&shared, &Archives::new(&folder.0)).visited().unwrap();
    assert_eq!(running.next_blocking().unwrap(), [PathBuf::from(r"C:\often"), PathBuf::from(r"C:\once")]);
}

fn home_never() -> backend_core::home::NeverSuggest {
    backend_core::home::NeverSuggest::default()
}
