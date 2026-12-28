use std::path::Path;

use backend_core::items::ItemKind;
use plugin_api::Wish;

use super::{
    copies::copy_of,
    small_server::{SECRET, SmallServer},
    *,
};
use crate::{
    archives::Archives,
    drives::{Drives, Found},
    files::{FolderEvent, Look},
};
use backend_core::navigation::Place;

fn connect(small: &SmallServer) -> Connected {
    small.remote.connect(&small.server.name).unwrap().next_blocking().unwrap()
}

fn all(running: Running<&'static str>) -> Vec<&'static str> {
    std::iter::from_fn(|| running.next_blocking()).collect()
}

fn new(server: Server) -> NewServer {
    NewServer { before: None, server, password: String::new(), is_kept: false }
}

#[test]
fn signing_in_asks_for_the_password() {
    let mut small = SmallServer::new("Sign in");
    assert_eq!(connect(&small), Connected::To(small.path("")));
    small.forget_password();
    let other = SmallServer::new("Sign in elsewhere");
    let without = Server { user: "somebody".into(), name: "Other user".into(), ..other.server.clone() };
    other.settings.try_out(|settings| settings.servers.push(without.clone()));
    let answer = other.remote.connect("other USER").unwrap().next_blocking();
    assert_eq!(answer, Some(Connected::NeedsPassword { was_wrong: false }));
    assert_eq!(all(other.remote.set_password("Other user", "wrong".into(), false).unwrap()), Vec::<&str>::new());
    let answer = other.remote.connect("Other user").unwrap().next_blocking();
    assert_eq!(answer, Some(Connected::NeedsPassword { was_wrong: true }));
    assert_eq!(all(other.remote.remove("Other user").unwrap()), Vec::<&str>::new());
    assert_eq!(secrets::read(&without.secret()).unwrap(), None, "the password goes with the server");
    assert_eq!(connect(&other), Connected::To(other.path("")), "the other account stays");
    let answer = other.remote.connect("Nobody").unwrap().next_blocking();
    assert_eq!(answer, Some(Connected::Failed("unknown_server")));
}

#[test]
fn servers_are_added_changed_and_removed() {
    let small = SmallServer::new("Change me");
    let (remote, server) = (&small.remote, small.server.clone());
    let named = |name: &str| Server { name: name.into(), ..server.clone() };
    assert_eq!(remote.problem(&new(named("change ME"))), Some("name_taken"));
    assert_eq!(remote.problem(&new(named(r"a\b"))), Some("bad_name"));
    assert_eq!(remote.problem(&new(Server { host: "a b".into(), ..named("x") })), Some("bad_address"));
    let sftp = Server { kind: ServerKind::Sftp, user: String::new(), ..named("x") };
    assert_eq!(remote.problem(&new(sftp)), Some("no_user"));

    assert_eq!(all(remote.trust("Change me", "SHA256:abc".into()).unwrap()), Vec::<&str>::new());
    let change = NewServer { before: Some("Change me".into()), ..new(named("Changed")) };
    assert_eq!(all(remote.save(change).unwrap()), Vec::<&str>::new());
    let names: Vec<_> = remote.servers().into_iter().map(|server| server.name).collect();
    assert_eq!(names, ["Changed"]);
    assert_eq!(remote.server("Changed").unwrap().identity.as_deref(), Some("SHA256:abc"));
    assert_eq!(secrets::read(&server.secret()).unwrap().as_deref(), Some(SECRET), "the same account");

    // Another address is another server, whatever it is called.
    let moved = Server { host: "localhost".into(), ..named("Changed") };
    let change = NewServer { before: Some("Changed".into()), password: "another secret".into(), ..new(moved.clone()) };
    assert_eq!(all(remote.save(change).unwrap()), Vec::<&str>::new());
    assert_eq!(remote.server("Changed").unwrap().identity, None);
    assert_eq!(secrets::read(&server.secret()).unwrap(), None);
    assert_eq!(secrets::read(&moved.secret()).unwrap().as_deref(), Some("another secret"));
    let saved = std::fs::read_to_string(small.here.0.join("data/settings.json")).unwrap();
    assert!(saved.contains("localhost") && !saved.contains("another secret"), "{saved}");
    assert_eq!(all(remote.remove("Changed").unwrap()), Vec::<&str>::new());
    assert!(remote.servers().is_empty());
    assert_eq!(secrets::read(&moved.secret()).unwrap(), None);
}

/// The names after the first list and after each change of the folder.
fn names(small: &SmallServer, folder: &str) -> Result<Vec<String>, &'static str> {
    let place = Place::Folder(small.path(folder));
    let (running, _open) =
        crate::Engine::new(&small.here.0.join("data")).files.open(&place, Look::default(), None).unwrap();
    loop {
        match running.next_blocking().unwrap() {
            FolderEvent::Rows(rows) if !rows.is_loading => {
                return Ok(rows.visible.iter().map(|at| rows.items[*at].name.clone()).collect());
            }
            FolderEvent::Failed { code, above } => {
                assert_eq!(above, (code == "not_found").then(|| small.path("")));
                return Err(code);
            }
            _ => {}
        }
    }
}

#[test]
fn folders_open_like_others() {
    let mut small = SmallServer::new("Open");
    let root = &small.ftp.state.root;
    root.write("b.txt", b"b");
    root.write(".hidden", b"");
    root.write("a/inside.txt", b"inside");
    assert_eq!(names(&small, "").unwrap(), ["a", "b.txt"]);
    assert_eq!(names(&small, "a").unwrap(), ["inside.txt"]);
    assert_eq!(names(&small, "gone/deeper"), Err("not_found"));

    let drives = Drives::new(&Archives::new(&Shared::new(&small.here.0.join("data"))));
    let found = drives.look(["b.txt", "a", "a/x/y"].map(|path| small.path(path)).into()).unwrap();
    let found: Vec<_> = std::iter::from_fn(|| found.next_blocking()).map(|(_, found)| found).collect();
    assert_eq!(found, [Found::File, Found::Folder, Found::Gone { nearest: Some(small.path("a")) }]);
    let inside = drives.folders_in(small.path(""), false).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(inside.folders, [small.path("a")]);
    assert_eq!(places::is_known(&small.path("whatever")), Some(true));
    assert_eq!(places::is_known(Path::new(r"\\.\@Nobody\x")), Some(false));
    assert_eq!(places::is_known(Path::new(r"C:\x")), None);

    small.forget_password();
    small.settings.try_out(|settings| settings.servers[0].user = "somebody".into());
    assert_eq!(names(&small, ""), Err("needs_password"));
}

#[test]
fn a_copy_to_look_at_is_made_once_and_cannot_be_changed() {
    let small = SmallServer::new("Copies");
    let file = small.ftp.state.root.write("a/photo.jpg", b"picture");
    let copy = |most| copy_of(&small.path("a/photo.jpg"), most, &|| Wish::GoOn, &mut |_| {});
    let left = small.here.0.join("data/opened/old");
    std::fs::create_dir_all(&left).unwrap();
    assert_eq!(copy(3), Err(OperationError::Remote("too_large")));
    let first = copy(100).unwrap();
    assert!(!left.exists(), "those of the last time are gone");
    assert_eq!(first.file_name().unwrap(), "photo.jpg");
    assert_eq!(std::fs::read(&first).unwrap(), b"picture");
    assert!(first.metadata().unwrap().permissions().readonly());
    assert_eq!(copy(100).unwrap(), first);
    std::fs::write(file, b"changed!").unwrap();
    let second = copy(100).unwrap();
    assert_eq!(std::fs::read(second).unwrap(), b"changed!");
    assert_eq!(copy_of(&small.path("a"), 100, &|| Wish::GoOn, &mut |_| {}), Err(OperationError::NotFound));
    assert_eq!(places::look(&small.path("a")).unwrap().unwrap().kind, ItemKind::Folder);
}
