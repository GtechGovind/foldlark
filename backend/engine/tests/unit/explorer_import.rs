use std::{fs, path::Path};

use super::*;
use crate::Engine;

/// A folder that goes away again, with an engine that keeps its data there.
struct Test(PathBuf, Engine);

impl Test {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("explorer-import-{name}-{}", std::process::id()));
        fs::create_dir_all(folder.join("one")).unwrap();
        fs::create_dir_all(folder.join("two")).unwrap();
        let engine = Engine::new(&folder.join("data"));
        Self(folder, engine)
    }

    fn take(&self, names: &[&str]) -> Imported {
        let pins = names.iter().map(|name| self.0.join(name)).collect();
        let choices = ExplorerChoices { show_hidden: Some(true), ..ExplorerChoices::default() };
        take(&self.1.home, &self.1.settings, &choices, pins).unwrap()
    }

    fn pins(&self) -> Vec<PathBuf> {
        self.1.home.pins().into_iter().map(|pin| pin.path).collect()
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn unpin(home: &Home, path: &Path) {
    let done = home.unpin(path).unwrap();
    assert_eq!(done.next_blocking(), None);
}

#[test]
fn pins_come_over_once_and_missing_folders_are_counted() {
    let test = Test::new("pins");
    let (one, two) = (test.0.join("one"), test.0.join("two"));
    assert_eq!(test.take(&["one", "gone", "two"]), Imported { pins: 2, gone: 1, settings: 1 });
    assert_eq!(test.pins(), [one.clone(), two.clone()]);

    // The user changes both. Importing again brings nothing back and nothing twice.
    unpin(&test.1.home, &one);
    test.1.settings.change(|settings| settings.show_hidden = false).unwrap();
    assert_eq!(test.take(&["one", "gone", "two"]), Imported { pins: 0, gone: 1, settings: 0 });
    assert_eq!(test.pins(), [two]);
    assert!(!test.1.settings.read(|settings| settings.show_hidden));
}

#[test]
fn an_own_pin_is_not_doubled() {
    let test = Test::new("own");
    let pinned = test.1.home.pin(&test.0.join("two")).unwrap();
    assert_eq!(pinned.next_blocking(), None);
    assert_eq!(test.take(&["one", "two"]).pins, 1);
    assert_eq!(test.pins(), [test.0.join("two"), test.0.join("one")]);
}
