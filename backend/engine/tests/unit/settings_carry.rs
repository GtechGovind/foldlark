use std::{thread, time::Duration};

use backend_core::settings::Theme;

use super::*;
use crate::{Engine, settings::SettingsNews};

/// Several PCs with one folder between them.
struct Test(PathBuf);

impl Test {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("carry-{name}-{}", std::process::id()));
        fs::create_dir_all(folder.join("cloud")).unwrap();
        Self(folder)
    }

    fn pc(&self, name: &str) -> SettingsStore {
        Engine::new(&self.0.join(name)).settings
    }

    fn join(&self, pc: &SettingsStore) -> Exchanged {
        pc.share(Some(self.0.join("cloud"))).unwrap().next_blocking().unwrap().unwrap()
    }

    fn copies(&self) -> usize {
        let names = fs::read_dir(self.0.join("cloud")).unwrap().map(|entry| entry.unwrap().file_name());
        names.filter(|name| name.to_string_lossy().contains("copy")).count()
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn theme(pc: &SettingsStore) -> Theme {
    pc.read(|settings| settings.theme)
}

fn set(pc: &SettingsStore, theme: Theme) {
    pc.change(|settings| settings.theme = theme).unwrap();
}

#[test]
fn an_export_comes_in_on_another_pc_and_leaves_what_belongs_to_it() {
    let test = Test::new("export");
    let (a, b) = (test.pc("a"), test.pc("b"));
    let file = test.0.join("mine.json");
    a.change(|settings| (settings.theme, settings.start_with_windows) = (Theme::Dark, true)).unwrap();
    assert_eq!(a.export(file.clone()).unwrap().next_blocking(), Some(Ok(())));
    assert_eq!(b.import(file.clone()).unwrap().next_blocking(), Some(Ok(())));
    assert_eq!((theme(&b), b.read(|settings| settings.start_with_windows)), (Theme::Dark, false));
    fs::write(&file, r#"{"name": "something else"}"#).unwrap();
    assert_eq!(b.import(file.clone()).unwrap().next_blocking(), Some(Err("broken")));
    assert_eq!(b.import(test.0.join("gone.json")).unwrap().next_blocking(), Some(Err("failed")));
    assert_eq!(theme(&b), Theme::Dark);
}

#[test]
fn two_pcs_follow_each_other_through_a_folder() {
    let test = Test::new("share");
    let (a, b) = (test.pc("a"), test.pc("b"));
    set(&a, Theme::Dark);
    assert_eq!(test.join(&a), Exchanged::default());
    // The second one finds settings there. Its own are kept as a copy.
    set(&b, Theme::Light);
    assert_eq!(test.join(&b), Exchanged { changed: true, kept_copy: true });
    assert_eq!((theme(&b), test.copies()), (Theme::Dark, 1));

    set(&b, Theme::Light);
    assert_eq!(a.exchange(), Ok(Exchanged { changed: true, kept_copy: false }));
    assert_eq!((theme(&a), test.copies()), (Theme::Light, 1));
    assert_eq!(b.exchange(), Ok(Exchanged::default()), "nothing goes back and forth");
}

#[test]
fn changes_at_once_keep_the_newest_and_a_copy_of_the_other() {
    let test = Test::new("both");
    let (a, b) = (test.pc("a"), test.pc("b"));
    let shared = test.0.join("cloud").join(SHARED_NAME);
    test.join(&a);
    test.join(&b);
    let before = fs::read(&shared).unwrap();
    set(&a, Theme::Dark);
    let from_a = fs::read(&shared).unwrap();
    // The cloud is slow, so the second PC still sees the old file.
    fs::write(&shared, before).unwrap();
    thread::sleep(Duration::from_millis(5));
    set(&b, Theme::Light);
    // Now the version of the first PC arrives there.
    fs::write(&shared, from_a).unwrap();
    assert_eq!(b.exchange(), Ok(Exchanged { changed: false, kept_copy: true }));
    assert_eq!((theme(&b), test.copies()), (Theme::Light, 1));
    assert_eq!(a.exchange(), Ok(Exchanged { changed: true, kept_copy: false }));
    assert_eq!((theme(&a), test.copies()), (Theme::Light, 1), "both agree and there is one copy");
}

#[test]
fn a_folder_that_is_away_or_damaged_costs_nothing() {
    let test = Test::new("away");
    let a = test.pc("a");
    test.join(&a);
    let (cloud, away) = (test.0.join("cloud"), test.0.join("away"));
    fs::rename(&cloud, &away).unwrap();
    set(&a, Theme::Dark);
    assert!(a.exchange().is_err() && !cloud.exists());
    fs::rename(&away, &cloud).unwrap();
    a.exchange().unwrap();
    let read = || Carried::read(&fs::read(cloud.join(SHARED_NAME)).unwrap()).unwrap();
    assert_eq!(read().settings["theme"], "dark", "it catches up");
    fs::write(cloud.join(SHARED_NAME), "{\"sav").unwrap();
    a.exchange().unwrap();
    assert_eq!((read().settings["theme"].as_str(), test.copies()), (Some("dark"), 1));
}

#[test]
fn a_change_from_elsewhere_is_heard() {
    let test = Test::new("heard");
    let (a, b) = (test.pc("a"), test.pc("b"));
    test.join(&a);
    test.join(&b);
    let news = a.watch().unwrap();
    // The watch begins on another thread. Whatever comes before it is found at its start.
    set(&b, Theme::Dark);
    assert_eq!(news.next_blocking(), Some(SettingsNews::Changed));
    assert_eq!(theme(&a), Theme::Dark);
}
