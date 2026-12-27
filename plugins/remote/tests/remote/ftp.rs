use std::sync::atomic::Ordering::SeqCst;

use backend_core::settings::{Server, ServerKind};
use plugin_api::remote::End;

use crate::{cases, ftp_server::FtpServer, support::*};

fn start(is_old: bool) -> (FtpServer, Server, Secret) {
    let running = FtpServer::new(is_old);
    let server = server(ServerKind::Ftp, running.port);
    let secret = Secret::new(&server, SECRET);
    (running, server, secret)
}

#[test]
fn everything_works() {
    for is_old in [false, true] {
        let (running, server, _secret) = start(is_old);
        assert_eq!(connect(&server).unwrap(), "");
        cases::everything(&server, "");
        running.state.is_slow.store(true, SeqCst);
        cases::stopped(&server, "", 24 << 20);
        assert!(running.state.logins.load(SeqCst) < 10, "connections are used again");
    }
}

#[test]
fn a_file_that_was_cut_off_goes_on() {
    let (running, server, _secret) = start(false);
    let here = Folder::new();
    let all = bytes(5 << 20);
    let file = here.write("large.bin", &all);
    running.state.cut_after.store(2 << 20, SeqCst);
    work(&server, copy(End::Here(file), there("large.bin"))).unwrap();
    assert!(running.state.root.read("large.bin") == all);
    running.state.cut_after.store(3 << 20, SeqCst);
    work(&server, copy(there("large.bin"), End::Here(here.0.join("down.bin")))).unwrap();
    assert!(here.read("down.bin") == all);
    let starts = running.state.starts.lock().unwrap().clone();
    assert!(starts.len() == 4 && starts[0] == 0 && starts[1] > 0 && starts[2] == 0 && starts[3] > 0, "{starts:?}");
    assert_eq!(running.state.root.all(), ["large.bin"]);
    assert_eq!(here.all(), ["down.bin", "large.bin"]);
}

#[test]
fn a_wrong_password_and_a_missing_one_are_told() {
    let (_running, server, secret) = start(false);
    let _other = Secret::new(&server, "wrong");
    assert_eq!(connect(&server), Err("wrong_password".into()));
    drop(secret);
    assert_eq!(connect(&server), Err("needs_password".into()));
}

#[test]
fn a_server_that_is_not_there_is_told() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let gone = Server { user: String::new(), ..server(ServerKind::Ftp, port) };
    assert_eq!(connect(&gone), Err("refused".into()));
    let strange = Server { host: "-oProxyCommand=calc".into(), ..gone };
    assert_eq!(connect(&strange), Err("bad_address".into()));
}

#[test]
fn names_with_a_new_line_never_become_a_command() {
    let (running, server, _secret) = start(false);
    let path = backend_core::navigation::to_name(b"a\r\nDELE /b");
    running.state.root.write("b", b"");
    let new = plugin_api::remote::Step::New { server: 0, path, kind: backend_core::items::ItemKind::Folder };
    assert_eq!(work(&server, new), Err("bad_name".into()));
    assert_eq!(running.state.root.all(), ["b"]);
}
