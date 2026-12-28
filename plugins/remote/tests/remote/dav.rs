use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
};

use backend_core::settings::{Server, ServerKind};
use plugin_api::remote::End;

use crate::{
    cases,
    http_server::{Request, Response, decode, ranged, serve, status},
    support::*,
};

struct Dav {
    root: Folder,
    asks_digest: bool,
    /// Breaks the next upload or download after so many bytes.
    cut_after: AtomicUsize,
    ranges: Mutex<Vec<Option<String>>>,
    is_moved: AtomicBool,
    is_slow: AtomicBool,
}

impl Dav {
    fn is_in(&self, request: &Request) -> bool {
        let Some(header) = request.header("authorization") else { return false };
        if self.asks_digest {
            // The proof itself is compared with the standard in the unit tests.
            header.starts_with("Digest ") && header.contains("nonce=\"abc\"") && header.contains("username=\"test\"")
        } else {
            // "test:s"ecret ü"
            header == "Basic dGVzdDpzImVjcmV0IMO8"
        }
    }

    fn path(&self, address: &str) -> PathBuf {
        let address = address.strip_prefix("/files").unwrap();
        self.root.0.join(decode(address).trim_matches('/'))
    }

    fn answer(&self, request: &Request) -> Response {
        if self.is_moved.load(SeqCst) {
            let to = ("Location", "http://127.0.0.1:1/".to_owned());
            return Response { headers: vec![to], ..status(302) };
        }
        if !self.is_in(request) {
            let way =
                if self.asks_digest { "Digest realm=\"r\", nonce=\"abc\", qop=\"auth\"" } else { "Basic realm=\"r\"" };
            return Response { headers: vec![("WWW-Authenticate", way.into())], ..status(401) };
        }
        let path = self.path(&request.address);
        let is_folder = path.is_dir();
        if !path.exists() && !matches!(&*request.verb, "PUT" | "MKCOL") {
            return status(404);
        }
        let done = |result: std::io::Result<()>| status(if result.is_ok() { 204 } else { 500 });
        match &*request.verb {
            "PROPFIND" if is_folder && !request.address.ends_with('/') => status(301),
            "PROPFIND" => {
                let mut body = "<D:multistatus xmlns:D=\"DAV:\">".to_owned();
                let mut add = |address: &str, path: &PathBuf| {
                    let kind = if path.is_dir() { "<D:collection/>" } else { "" };
                    let size = path.metadata().unwrap().len();
                    body += &format!(
                        "<D:response><D:href>{address}</D:href><D:propstat><D:prop><D:resourcetype>{kind}\
                         </D:resourcetype><D:getcontentlength>{size}</D:getcontentlength></D:prop></D:propstat>\
                         </D:response>"
                    );
                };
                add(&request.address, &path);
                if is_folder && request.header("depth") == Some("1") {
                    for item in fs::read_dir(&path).unwrap() {
                        let item = item.unwrap();
                        let name = item.file_name().into_string().unwrap();
                        let name: String = name.bytes().map(|byte| format!("%{byte:02x}")).collect();
                        let end = if item.path().is_dir() { "/" } else { "" };
                        add(&format!("{}{name}{end}", request.address), &item.path());
                    }
                }
                Response { body: (body + "</D:multistatus>").into_bytes(), ..status(207) }
            }
            "MKCOL" if path.exists() => status(405),
            "MKCOL" => status(if fs::create_dir(path).is_ok() { 201 } else { 409 }),
            "DELETE" if is_folder => done(fs::remove_dir_all(path)),
            "DELETE" => done(fs::remove_file(path)),
            "MOVE" => {
                let to = request.header("destination").unwrap();
                let to = self.path(&to[to.find("/files").unwrap()..]);
                if to.exists() && request.header("overwrite") == Some("F") {
                    return status(412);
                }
                done(fs::rename(path, to))
            }
            "GET" => {
                self.ranges.lock().unwrap().push(request.header("range").map(str::to_owned));
                let mut response = ranged(request, &fs::read(path).unwrap());
                let cut = self.cut_after.swap(usize::MAX, SeqCst);
                response.is_slow = self.is_slow.load(SeqCst);
                response.cut_after = (cut < response.body.len()).then_some(cut);
                response
            }
            "PUT" => done(fs::write(path, &request.body)),
            _ => status(501),
        }
    }
}

fn start(asks_digest: bool) -> (Arc<Dav>, Server, Secret) {
    let running = Arc::new(Dav {
        root: Folder::new(),
        asks_digest,
        cut_after: AtomicUsize::new(usize::MAX),
        ranges: Mutex::default(),
        is_moved: AtomicBool::new(false),
        is_slow: AtomicBool::new(false),
    });
    let (answers, takes) = (running.clone(), running.clone());
    let takes = move |request: &Request, size| {
        slow_down(takes.is_slow.load(SeqCst));
        let goes_on = request.verb != "PUT" || size < takes.cut_after.load(SeqCst);
        if !goes_on {
            takes.cut_after.store(usize::MAX, SeqCst);
        }
        goes_on
    };
    let port = serve(move |request| answers.answer(request), takes);
    let server = Server { folder: "/files/".into(), ..server(ServerKind::WebDav, port) };
    let secret = Secret::new(&server, SECRET);
    (running, server, secret)
}

#[test]
fn everything_works() {
    for asks_digest in [false, true] {
        let (running, server, _secret) = start(asks_digest);
        assert_eq!(connect(&server).unwrap(), "files");
        cases::everything(&server, "files");
        running.is_slow.store(true, SeqCst);
        cases::stopped(&server, "files", 24 << 20);
    }
}

#[test]
fn a_download_that_was_cut_off_goes_on_and_an_upload_starts_again() {
    let (running, server, _secret) = start(false);
    let here = Folder::new();
    let all = bytes(5 << 20);
    let file = here.write("large.bin", &all);
    running.cut_after.store(2 << 20, SeqCst);
    work(&server, copy(End::Here(file), there("files/large.bin"))).unwrap();
    assert!(running.root.read("large.bin") == all);
    running.cut_after.store(3 << 20, SeqCst);
    work(&server, copy(there("files/large.bin"), End::Here(here.0.join("down.bin")))).unwrap();
    assert!(here.read("down.bin") == all);
    let ranges = running.ranges.lock().unwrap().clone();
    assert!(ranges.len() == 2 && ranges[0].is_none() && ranges[1].is_some(), "{ranges:?}");
    assert_eq!(running.root.all(), ["large.bin"]);
}

#[test]
fn problems_are_told() {
    let (running, server, secret) = start(false);
    running.is_moved.store(true, SeqCst);
    assert_eq!(connect(&server), Err("moved".into()));
    running.is_moved.store(false, SeqCst);
    let other = Server { folder: "/files/none".into(), ..server.clone() };
    assert_eq!(connect(&other), Err("not_found".into()));
    drop(secret);
    assert_eq!(connect(&server), Err("needs_password".into()));
    let _secret = Secret::new(&server, "wrong");
    assert_eq!(connect(&server), Err("wrong_password".into()));
}
