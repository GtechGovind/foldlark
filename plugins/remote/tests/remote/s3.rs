use std::sync::{Arc, atomic::Ordering::SeqCst};

use backend_core::{
    items::ItemKind,
    settings::{Server, ServerKind},
};
use plugin_api::remote::{End, Step};

use crate::{cases, s3_server::S3Server, support::*};

fn start() -> (Arc<S3Server>, Server, Secret) {
    let (running, port) = S3Server::start();
    let server = server(ServerKind::S3, port);
    let secret = Secret::new(&server, SECRET);
    (running, server, secret)
}

#[test]
fn everything_works() {
    let (running, server, _secret) = start();
    assert_eq!(connect(&server).unwrap(), "");
    assert_eq!(names(&server, ""), ["bucket"]);
    let inside = Server { folder: "bucket/".into(), ..server.clone() };
    assert_eq!(connect(&inside).unwrap(), "bucket");
    cases::everything(&server, "bucket");
    assert!(running.names().is_empty(), "{:?}", running.names());
    running.is_slow.store(true, SeqCst);
    cases::stopped(&server, "bucket", 24 << 20);
    assert!(running.uploads.lock().unwrap().is_empty(), "pieces stay behind");
}

#[test]
fn only_the_missing_pieces_are_sent_again() {
    let (running, server, _secret) = start();
    let here = Folder::new();
    let all = bytes(30 << 20);
    let file = here.write("large.bin", &all);
    running.cut_piece.store(3, SeqCst);
    work(&server, copy(End::Here(file), there("bucket/large.bin"))).unwrap();
    assert!(running.files.lock().unwrap()["bucket/large.bin"] == all);
    // Four pieces, and none of them twice.
    assert_eq!(running.pieces.load(SeqCst), 4);
}

#[test]
fn many_names_come_on_several_pages() {
    let (running, server, _secret) = start();
    for number in 0..20 {
        running.files.lock().unwrap().insert(format!("bucket/f/{number:02}/x"), Vec::new());
        running.files.lock().unwrap().insert(format!("bucket/f/{number:02}.txt"), Vec::new());
    }
    assert_eq!(names(&server, "bucket/f").len(), 40);
    assert_eq!(list(&server, "bucket/f").unwrap().iter().filter(|entry| entry.kind == ItemKind::Folder).count(), 20);
    work(&server, Step::Delete { server: 0, path: "bucket/f".into() }).unwrap();
    assert!(running.names().is_empty());
}

#[test]
fn problems_are_told() {
    let (_running, server, secret) = start();
    let other = Server { folder: "none".into(), ..server.clone() };
    assert_eq!(connect(&other), Err("not_found".into()));
    let new = |path: &str| Step::New { server: 0, path: path.into(), kind: ItemKind::Folder };
    assert_eq!(work(&server, new("new")), Err("only_in_buckets".into()));
    drop(secret);
    assert_eq!(connect(&server), Err("needs_password".into()));
    let _secret = Secret::new(&server, "wrong");
    assert_eq!(connect(&server), Err("wrong_password".into()));
}
