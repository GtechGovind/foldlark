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
    shell::{Ask, Choice, Image, LookAt, LookPart, MenuPart, Place, Target},
};

const LONG: Duration = Duration::from_secs(30);

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("undofold-shell-program-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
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
    let program = PathBuf::from(env!("CARGO_BIN_EXE_undofold-shell-host"));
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
        let parts = menu(&plugin, Target { folder: folder.0.clone(), items, is_drop: false }, false);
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
    let target = Target { folder: folder.0.clone(), items: vec![folder.file("a.txt")], is_drop: false };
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
    let gone = Target { folder: r"C:\no-such-folder-7f3a".into(), items: Vec::new(), is_drop: false };
    let ask = |ask: Ask| -> Result<(), _> { plugin.call(&ask, LONG, &|| false, &mut |_: MenuPart| ()) };
    let failed = |code: &str| Err(PluginError::Failed(code.into()));
    assert_eq!(ask(Ask::Menu { target: gone.clone(), skip: Vec::new(), one_by_one: false }), failed("not_found"));
    let choice = Choice::Verb { key: "Directory".into(), verb: "open".into() };
    assert_eq!(ask(Ask::Run { target: gone, choice }), failed("not_found"));
    assert_eq!(ask(Ask::Send { files: Vec::new(), to: r"C:\".into() }), failed("not_found"));
}

#[test]
fn looks_come_from_the_programs_that_know_the_files() {
    let folder = Temp::new();
    let files = ["a.url", "b.txt", "c.svg", "d.pdf", "e.docx"].map(|name| folder.file(name));
    let picture = folder.0.join("f.bmp");
    // One blue pixel.
    let mut bitmap = b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x01\0\0\0\x01\0\x18\0".to_vec();
    bitmap.resize(54, 0);
    bitmap.extend([255, 0, 0, 0]);
    fs::write(&picture, bitmap).unwrap();
    let files = files.into_iter().chain([picture]).map(|path| LookAt { path, icon: true, inside: true }).collect();
    let (mut icons, mut insides) = (Vec::new(), Vec::new());
    let started = Instant::now();
    let answer: Result<(), _> =
        plugin().call(&Ask::Looks { files, edge: 64 }, LONG, &|| false, &mut |part| match part {
            LookPart::Begins(at) => println!("{at} at {:?}", started.elapsed()),
            LookPart::Icon(at, icon) => {
                assert!(icon.is_whole(64));
                icons.push(at);
            }
            LookPart::Inside(at, inside) => {
                assert!(inside.is_whole(64));
                insides.push(at);
            }
            LookPart::Badges(at, badges) => println!("  {at} has {} badges", badges.len()),
        });
    assert_eq!(answer, Ok(()));
    println!("icons {icons:?}, insides {insides:?}");
    assert!(icons.contains(&0), "a shortcut has an icon of its own");
    assert!(insides.contains(&5), "Windows makes a picture of a picture");
}

/// With the preview program for fonts and rich text that every Windows has, and Office where it is installed.
#[test]
fn a_preview_program_draws_the_file() {
    let folder = Temp::new();
    let plugin = plugin();
    let text = folder.file("a.rtf");
    fs::write(&text, br"{\rtf1\ansi\fs96 Undofold}").unwrap();
    let font = folder.0.join("b.ttf");
    fs::copy(r"C:\Windows\Fonts\arial.ttf", &font).unwrap();
    for file in [text, font, folder.file("a.no-such-kind-7f3a"), folder.0.join("gone.rtf")] {
        let mut images = Vec::new();
        let ask = Ask::Page { file: file.clone(), width: 600, height: 400 };
        let started = Instant::now();
        let answer: Result<(), _> = plugin.call(&ask, LONG * 2, &|| false, &mut |image: Image| images.push(image));
        println!("{:?}: {answer:?}, {} pictures in {:?}", file.file_name().unwrap(), images.len(), started.elapsed());
        assert!(images.iter().all(|image| image.is_whole(600) && (image.width, image.height) == (600, 400)));
        assert_eq!(answer.is_ok(), !images.is_empty());
        if file.ends_with("a.no-such-kind-7f3a") || file.ends_with("gone.rtf") {
            assert!(answer.is_err());
        }
    }
}
