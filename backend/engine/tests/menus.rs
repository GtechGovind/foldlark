//! The engine with a plugin that misbehaves. This test copies itself: once as the app and once as its plugin.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs,
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use backend_core::settings::Trouble;
use backend_engine::{
    Engine, Running,
    media::{Badge, Look, LookWanted},
    menus::*,
    shell::Verb,
};
use plugin_api::{
    Reply,
    shell::{Ask, Badge as SentBadge, LookPart, MenuPart},
};

fn main() {
    let program = std::env::current_exe().unwrap();
    match program.file_name().unwrap().to_str().unwrap() {
        "foldlark-shell-host.exe" => return plugin_api::serve("test", answer).unwrap(),
        "app.exe" => return checks(program.parent().unwrap()),
        _ => {}
    }
    let folder = std::env::temp_dir().join(format!("foldlark-engine-menus-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    for name in ["app.exe", "foldlark-shell-host.exe"] {
        fs::copy(&program, folder.join(name)).unwrap();
    }
    let result = Command::new(folder.join("app.exe")).status().unwrap();
    let _ = fs::remove_dir_all(&folder);
    assert!(result.success());
}

/// What the test plugin does. The name of the folder says how it behaves.
fn answer(ask: Ask, reply: &Reply) -> Result<(), &'static str> {
    match ask {
        Ask::Menu { target, skip, one_by_one } => {
            let behaves = target.folder.file_name().unwrap().to_str().unwrap().to_owned();
            for id in ["first", "bad", "last"].into_iter().filter(|id| !skip.iter().any(|skip| skip == id)) {
                let add_on = AddOn { id: id.into(), name: format!("The {id} one"), is_cloud: false };
                if one_by_one {
                    reply.part(&MenuPart::Begins(add_on.clone()));
                }
                match (id, behaves.as_str()) {
                    ("bad", "crash") => {
                        // The parts before are on their way.
                        thread::sleep(Duration::from_millis(50));
                        std::process::abort()
                    }
                    ("bad", "slow") => _ = reply.part(&MenuPart::Slow(add_on)),
                    ("bad", "hang") => thread::sleep(Duration::from_secs(60)),
                    _ => _ = reply.part(&MenuPart::Entries(add_on, vec![entry(id)])),
                }
            }
            Ok(())
        }
        Ask::Run { .. } => Err("changed"),
        Ask::SendPlaces => {
            reply.part(&vec![Place { name: "Mail".into(), path: "C:/mail".into(), icon: None }]);
            Ok(())
        }
        Ask::Send { .. } => Err("cancelled"),
        Ask::Verb { verb, .. } => Err(if verb == "properties" { "not_found" } else { "failed" }),
        Ask::Page { file, width, height } => {
            if file.ends_with("none.doc") {
                return Err("no_preview");
            }
            let image = |width| Image { width, height, rgba: vec![9; (width * height * 4) as usize] };
            // One with the wrong size, two good ones.
            [width + 1, width, width].into_iter().for_each(|width| _ = reply.part(&image(width)));
            if file.ends_with("crash.doc") {
                thread::sleep(Duration::from_millis(50));
                std::process::abort()
            }
            Ok(())
        }
        Ask::Looks { files, .. } => {
            for (at, file) in files.iter().enumerate() {
                reply.part(&LookPart::Begins(at));
                if file.path.ends_with("crash.doc") {
                    thread::sleep(Duration::from_millis(50));
                    std::process::abort()
                }
                let side = if file.path.ends_with("huge.doc") { 65 } else { 2 };
                let image = Image { width: side, height: side, rgba: vec![255; (side * side * 4) as usize] };
                if file.inside {
                    reply.part(&LookPart::Inside(at, image));
                }
                reply.part(&LookPart::Badges(at, vec![SentBadge::Link]));
                // A place that nobody asked about.
                reply.part(&LookPart::Badges(at + 1000, vec![SentBadge::Link]));
            }
            Ok(())
        }
    }
}

fn entry(label: &str) -> Entry {
    Entry {
        label: label.into(),
        icon: None,
        is_blocked: false,
        is_checked: false,
        starts_group: false,
        below: Vec::new(),
        choice: Choice::Verb { key: "k".into(), verb: "v".into() },
    }
}

fn all<T: Send + 'static>(job: std::io::Result<Running<T>>) -> Vec<T> {
    let job = job.unwrap();
    std::iter::from_fn(|| job.next_blocking()).collect()
}

fn target(behaves: &str) -> Target {
    Target { folder: Path::new("C:/").join(behaves), items: Vec::new(), is_drop: false }
}

fn labels(engine: &Engine, behaves: &str) -> Vec<String> {
    let entries = all(engine.menus.entries(target(behaves)));
    entries.into_iter().flat_map(|(_, entries)| entries).map(|entry| entry.label).collect()
}

fn troubles(engine: &Engine) -> Vec<(String, Option<Trouble>, bool)> {
    let read = |add_on: &backend_core::settings::AddOn| (add_on.id.clone(), add_on.trouble, add_on.is_off);
    engine.settings.read(|settings| settings.add_ons.iter().map(read).collect())
}

/// How many answers each file has. Those with a picture also have a badge.
fn looks(engine: &Engine, names: [&str; 3]) -> Vec<(usize, usize)> {
    let wanted = names.iter().enumerate().map(|(id, name)| LookWanted {
        id,
        path: Path::new("C:/").join(name),
        size: 1,
        modified: None,
        icon: false,
        inside: true,
    });
    let answers = all(engine.media.looks(wanted.collect(), 64));
    assert!(answers.iter().all(|(_, look)| match look {
        Look::Badges(badges) => *badges == [Badge::Link],
        Look::Inside(picture) => picture.width == 2,
        Look::Icon(_) => false,
    }));
    let count = |id| answers.iter().filter(|(other, _)| *other == id).count();
    (0..names.len()).map(|id| (id, count(id))).filter(|(_, count)| *count > 0).collect()
}

fn checks(folder: &Path) {
    let engine = Engine::new(&folder.join("data"));
    assert_eq!(labels(&engine, "good"), ["first", "bad", "last"]);
    assert_eq!(troubles(&engine), []);

    // Left out, named, and asked again the next time.
    assert_eq!(labels(&engine, "slow"), ["first", "last"]);
    assert_eq!(troubles(&engine), [("bad".into(), Some(Trouble::Slow), false)]);
    assert_eq!(labels(&engine, "good").len(), 3);

    // Nothing is shown twice after the new start, and the one that crashed is not asked any more.
    assert_eq!(labels(&engine, "crash"), ["first", "last"]);
    assert_eq!(troubles(&engine), [("bad".into(), Some(Trouble::Crashed), true)]);
    assert_eq!(labels(&engine, "crash"), ["first", "last"]);
    engine.settings.change(|settings| settings.use_add_on("bad", true)).unwrap();
    assert_eq!(labels(&engine, "good").len(), 3);

    let started = Instant::now();
    assert_eq!(labels(&engine, "hang"), ["first"]);
    assert!(started.elapsed() < Duration::from_secs(10));

    engine.settings.change(|settings| settings.other_menus = false).unwrap();
    assert_eq!(labels(&engine, "good"), [""; 0]);

    let choice = entry("x").choice;
    assert_eq!(all(engine.menus.choose(target("good"), choice)), ["changed"]);
    assert_eq!(all(engine.menus.send_places())[0][0].name, "Mail");
    assert_eq!(all(engine.menus.send_to(vec!["C:/a".into()], "C:/mail".into())), [""; 0]);

    assert_eq!(all(engine.menus.run_verb("C:/a".into(), Verb::Properties)), ["not_found"]);

    // The file that makes it crash has nothing, those after it have all, and it is not asked about again.
    assert_eq!(looks(&engine, ["a.doc", "crash.doc", "b.doc"]), [(0, 2), (2, 2)]);
    let started = Instant::now();
    assert_eq!(looks(&engine, ["crash.doc", "huge.doc", "b.doc"]), [(1, 1), (2, 2)]);
    drop(engine);
    // Also after a new start of the app.
    let engine = Engine::new(&folder.join("data"));
    assert_eq!(looks(&engine, ["crash.doc", "a.doc", "b.doc"]), [(1, 2), (2, 2)]);
    assert!(started.elapsed() < Duration::from_secs(4));

    let pages = |name: &str| {
        let pages = all(engine.media.page_by_others(Path::new("C:/").join(name), 30, 20));
        pages.into_iter().map(|page| page.map(|page| (page.width, page.height))).collect::<Vec<_>>()
    };
    assert_eq!(pages("a.doc"), [Ok((30, 20)); 2]);
    assert_eq!(pages("none.doc"), [Err("no_preview")]);
    assert_eq!(pages("crash.doc"), [Ok((30, 20)); 2], "what was drawn stays");

    // Without the plugin there is only nothing to add.
    drop(engine);
    fs::rename(folder.join("foldlark-shell-host.exe"), folder.join("gone.exe")).unwrap();
    let engine = Engine::new(&folder.join("data2"));
    assert_eq!(labels(&engine, "good"), [""; 0]);
    assert!(all(engine.menus.send_places()).is_empty());
    assert_eq!(looks(&engine, ["new.doc", "b.doc", "c.doc"]), []);
    assert_eq!(all(engine.menus.choose(target("good"), entry("x").choice)), ["plugin_missing"]);
    println!("menus with a bad plugin ... ok");
}
