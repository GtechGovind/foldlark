use super::*;
use crate::Engine;

struct Test(PathBuf, Themes);

impl Test {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("themes-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let themes = Engine::new(&folder).themes;
        Self(folder, themes)
    }

    fn save(&self, name: &str) -> String {
        let theme = ThemeFile { name: name.into(), ..ThemeFile::default() };
        self.1.save_new(theme).unwrap().next_blocking().unwrap().unwrap()
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn new_themes_get_a_free_name_and_broken_ones_are_not_listed() {
    let test = Test::new("list");
    let list = || test.1.list().unwrap().next_blocking().unwrap();
    assert_eq!(list(), []);
    assert_eq!((test.save("Mine"), test.save("Mine")), ("theme.json".into(), "theme-2.json".into()));
    fs::write(test.0.join("themes").join("bad.json"), "{").unwrap();
    fs::write(test.0.join("themes").join("notes.txt"), "{}").unwrap();
    assert_eq!(list().iter().map(|theme| &*theme.name).collect::<Vec<_>>(), ["Mine", "Mine 2"]);
}

#[test]
fn a_saved_edit_shows_and_a_mistake_is_told() {
    let test = Test::new("follow");
    let path = test.1.path(&test.save("Mine")).unwrap();
    let following = test.1.follow("theme.json".into()).unwrap();
    assert_eq!(following.next_blocking().unwrap().unwrap().name, "Mine");
    fs::write(&path, r##"{"colors": {"panel": "#123456"}}"##).unwrap();
    assert_eq!(following.next_blocking().unwrap().unwrap().color("panel"), Some(0x12_3456));
    fs::write(&path, r##"{"colors": {"panel": "blue"}}"##).unwrap();
    assert_eq!(following.next_blocking().unwrap(), Err("theme_bad_color"));
    fs::remove_file(&path).unwrap();
    assert_eq!(following.next_blocking().unwrap(), Err("not_found"));
}

#[test]
fn a_name_never_leads_out_of_the_folder() {
    let test = Test::new("names");
    for name in [r"..\settings.json", "../settings.json", r"C:\a.json", "C:a.json", "a.json:b.json", "..", "", "a.txt"]
    {
        assert_eq!(test.1.path(name), None, "{name}");
        assert_eq!(test.1.follow(name.into()).unwrap().next_blocking(), Some(Err("not_found")), "{name}");
    }
}
