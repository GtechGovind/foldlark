//! The real program, asked the way the app asks it. Nothing of another program is started.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use plugin_api::{
    Plugin, PluginError,
    shell::{Ask, Choice, MenuPart, Place, Target},
};

const LONG: Duration = Duration::from_secs(30);

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("foldlark-shell-program-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str) -> PathBuf {
        let file = self.0.join(name);
        fs::write(&file, "text").unwrap();
        file
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn plugin() -> Plugin {
    // A file in place of the folder for logs, so there are none.
    let program = PathBuf::from(env!("CARGO_BIN_EXE_foldlark-shell-host"));
    Plugin::at(program.clone(), vec![program.into()])
}

fn menu(plugin: &Plugin, target: Target, one_by_one: bool) -> Vec<MenuPart> {
    let mut parts = Vec::new();
    let ask = Ask::Menu { target, skip: Vec::new(), one_by_one };
    let started = Instant::now();
    let answer: Result<(), _> = plugin.call(&ask, LONG, &|| false, &mut |part| {
        if let MenuPart::Entries(add_on, entries) = &part {
            for entry in entries {
                let icon = if entry.icon.is_some() { "with icon" } else { "" };
                println!("  {:>5?} {} [{}] {icon} {}", started.elapsed(), entry.label, add_on.name, entry.below.len());
            }
        }
        parts.push(part);
    });
    assert_eq!(answer, Ok(()));
    parts
}

#[test]
fn every_kind_of_place_has_a_menu() {
    let folder = Temp::new();
    let plugin = plugin();
    let (text, picture) = (folder.file("a.txt"), folder.file("b.png"));
    let inside = folder.0.join("inside");
    fs::create_dir(&inside).unwrap();
    for items in [vec![], vec![text.clone()], vec![picture.clone()], vec![inside], vec![text, picture]] {
        println!("{:?}", items.iter().map(|item| item.file_name().unwrap()).collect::<Vec<_>>());
        let parts = menu(&plugin, Target { folder: folder.0.clone(), items }, false);
        for part in parts {
            if let MenuPart::Entries(_, entries) = part {
                assert!(!entries.is_empty());
                assert!(entries.iter().all(|entry| entry.icon.as_ref().is_none_or(|icon| icon.is_whole(64))));
            }
        }
    }
}

#[test]
fn asked_one_by_one_each_says_its_name_first() {
    let folder = Temp::new();
    let target = Target { folder: folder.0.clone(), items: vec![folder.file("a.txt")] };
    let mut now = None;
    for part in menu(&plugin(), target, true) {
        match part {
            MenuPart::Begins(add_on) => now = Some(add_on),
            MenuPart::Entries(add_on, _) | MenuPart::Slow(add_on) => assert_eq!(now.as_ref(), Some(&add_on)),
        }
    }
    // Every Windows has at least one add-on for files.
    assert!(now.is_some());
}

#[test]
fn send_to_lists_the_folder_of_windows() {
    let mut places: Vec<Place> = Vec::new();
    let answer: Result<(), _> =
        plugin().call(&Ask::SendPlaces, LONG, &|| false, &mut |part: Vec<Place>| places.extend(part));
    assert_eq!(answer, Ok(()));
    assert!(places.iter().all(|place| !place.name.is_empty() && !place.path.ends_with("desktop.ini")));
    println!("{:?}", places.iter().map(|place| (&place.name, place.icon.is_some())).collect::<Vec<_>>());
}

#[test]
fn what_is_gone_has_a_reason() {
    let plugin = plugin();
    let gone = Target { folder: r"C:\no-such-folder-7f3a".into(), items: Vec::new() };
    let ask = |ask: Ask| -> Result<(), _> { plugin.call(&ask, LONG, &|| false, &mut |_: MenuPart| ()) };
    let failed = |code: &str| Err(PluginError::Failed(code.into()));
    assert_eq!(ask(Ask::Menu { target: gone.clone(), skip: Vec::new(), one_by_one: false }), failed("not_found"));
    let choice = Choice::Verb { key: "Directory".into(), verb: "open".into() };
    assert_eq!(ask(Ask::Run { target: gone, choice }), failed("not_found"));
    assert_eq!(ask(Ask::Send { files: Vec::new(), to: r"C:\".into() }), failed("not_found"));
}
