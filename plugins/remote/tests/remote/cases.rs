//! What must be the same with every kind of server.

use backend_core::{items::ItemKind, settings::Server};
use plugin_api::remote::{Answer, End, Question, Step};

use crate::support::*;

/// `top` is a folder on the server that is empty.
pub fn everything(server: &Server, top: &str) {
    let at = |name: &str| if top.is_empty() { name.to_owned() } else { format!("{top}/{name}") };
    let new = |name: &str, kind| Step::New { server: 0, path: at(name), kind };
    let here = Folder::new();
    let (small, large) = (bytes(1234), bytes(3 << 20));
    here.write("up/ü ;#%+.txt", &small);
    here.write("up/inside/large.bin", &large);
    here.write("up/inside/empty.txt", b"");
    std::fs::create_dir(here.0.join("up/nothing")).unwrap();

    assert!(list(server, top).unwrap().is_empty());
    work(server, copy(End::Here(here.0.join("up")), there(&at("up")))).unwrap();
    assert_eq!(names(server, &at("up")), ["inside", "nothing", "ü ;#%+.txt"]);
    assert_eq!(names(server, &at("up/inside")), ["empty.txt", "large.bin"]);
    let entry = look(server, &at("up/inside/large.bin")).unwrap();
    assert_eq!((entry.kind, entry.size, &*entry.name), (ItemKind::File, large.len() as u64, "large.bin"));
    assert_eq!(look(server, &at("up/inside")).unwrap().kind, ItemKind::Folder);
    assert_eq!(look(server, &at("up/none")), None);

    let count = ask(&Question::Count { server: server.clone(), paths: vec![at("up")] }).unwrap();
    assert_eq!(count, Answer::Count { items: 6, bytes: (small.len() + large.len()) as u64 });

    work(server, copy(there(&at("up")), End::Here(here.0.join("down")))).unwrap();
    assert_eq!(here.read("down/ü ;#%+.txt"), small);
    assert!(here.read("down/inside/large.bin") == large);
    let own: Vec<_> = here.all().into_iter().filter(|name| name.starts_with("down")).collect();
    let same = ["down/", "down/inside/", "down/inside/empty.txt", "down/inside/large.bin", "down/nothing/"];
    assert_eq!(own, [&same[..], &["down/ü ;#%+.txt"]].concat());

    // Nothing is replaced without a yes.
    let other = here.write("other.txt", b"other");
    let exists = Err("already_exists".to_owned());
    assert_eq!(work(server, copy(End::Here(other.clone()), there(&at("up/ü ;#%+.txt")))), exists);
    assert_eq!(work(server, copy(there(&at("up/ü ;#%+.txt")), End::Here(other.clone()))), exists);
    assert_eq!(here.read("other.txt"), b"other");
    let replace = |from, to| Step::Copy { from, to, replace: true, moving: false };
    work(server, replace(End::Here(other.clone()), there(&at("up/ü ;#%+.txt")))).unwrap();
    assert_eq!(look(server, &at("up/ü ;#%+.txt")).unwrap().size, 5);
    work(server, replace(there(&at("up/ü ;#%+.txt")), End::Here(here.0.join("down/inside/large.bin")))).unwrap();
    assert_eq!(here.read("down/inside/large.bin"), b"other");

    // New, renamed, moved and copied on the server.
    work(server, new("new", ItemKind::Folder)).unwrap();
    work(server, new("new/file.txt", ItemKind::File)).unwrap();
    assert_eq!(work(server, new("new", ItemKind::Folder)), exists);
    assert_eq!(work(server, new("new/file.txt", ItemKind::File)), exists);
    let moving =
        |from: &str, to: &str| Step::Copy { from: there(&at(from)), to: there(&at(to)), replace: false, moving: true };
    work(server, moving("up", "new/up 2")).unwrap();
    assert_eq!(names(server, &at("new")), ["file.txt", "up 2"]);
    assert_eq!(names(server, &at("new/up 2/inside")), ["empty.txt", "large.bin"]);
    assert_eq!(look(server, &at("up")), None);
    assert_eq!(work(server, moving("new/file.txt", "new/up 2/inside/large.bin")), exists);
    assert_eq!(work(server, moving("new", "new/up 2/new")), Err("into_itself".into()));
    work(server, copy(there(&at("new/up 2")), there(&at("again")))).unwrap();
    work(server, copy(there(&at("again/inside/large.bin")), End::Here(here.0.join("large.bin")))).unwrap();
    assert!(here.read("large.bin") == large);

    // Moved from here, and back.
    work(server, Step::Copy { from: End::Here(here.0.join("up")), to: there(&at("up")), replace: false, moving: true })
        .unwrap();
    assert!(!here.0.join("up").exists());
    work(server, Step::Copy { from: there(&at("up")), to: End::Here(here.0.join("up")), replace: false, moving: true })
        .unwrap();
    assert_eq!(look(server, &at("up")), None);
    assert!(here.read("up/inside/large.bin") == large);

    for name in ["new", "again"] {
        work(server, Step::Delete { server: 0, path: at(name) }).unwrap();
    }
    assert!(list(server, top).unwrap().is_empty(), "{:?}", names(server, top));
    assert_eq!(work(server, Step::Delete { server: 0, path: at("new") }), Err("not_found".into()));
}

/// Stops in the middle, and nothing stays behind on either side.
///
/// The server must be slow, or all would be done before anybody can stop it.
pub fn stopped(server: &Server, top: &str, size: usize) {
    let here = Folder::new();
    let large = here.write("large.bin", &bytes(size));
    let to = format!("{top}/large.bin");
    let to = to.trim_start_matches('/');
    let cancelled = Err("cancelled".to_owned());
    assert_eq!(work_until(server, copy(End::Here(large.clone()), there(to)), size as u64 / 4), cancelled);
    assert!(list(server, top).unwrap().is_empty(), "{:?}", names(server, top));
    work(server, copy(End::Here(large), there(to))).unwrap();
    let down = copy(there(to), End::Here(here.0.join("down.bin")));
    assert_eq!(work_until(server, down, size as u64 / 4), cancelled);
    assert_eq!(here.all(), ["large.bin"]);
}
