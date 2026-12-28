//! With Windows' own `ssh.exe`. It starts the finished program to ask for passwords, so these tests ask that too.

use std::{path::PathBuf, process::Command, sync::atomic::Ordering::SeqCst, time::Duration};

use backend_core::settings::{Server, ServerKind};
use plugin_api::{
    Plugin, PluginError,
    remote::{Answer, End, Question, Step},
};

use crate::{cases, ssh_server::SshServer, support::*};

/// The finished program, asked as the app asks it.
fn program() -> &'static Plugin {
    static PROGRAM: std::sync::OnceLock<Plugin> = std::sync::OnceLock::new();
    PROGRAM.get_or_init(|| Plugin::at(env!("CARGO_BIN_EXE_foldlark-remote").into(), Vec::new()))
}

pub fn ask_program(
    question: &Question,
    send: &dyn Fn(plugin_api::remote::Part) -> bool,
    stopped: &dyn Fn() -> bool,
) -> Result<Answer, String> {
    let result = program().call(question, Duration::from_secs(30), stopped, &mut |part| _ = send(part));
    result.map_err(|error| match error {
        PluginError::Failed(code) => code,
        PluginError::Stopped => "cancelled".into(),
        other => panic!("{other:?}"),
    })
}

fn has_ssh() -> bool {
    // An old Windows has none, and then there is nothing to test.
    backend_system::shell::system_folder().join(r"OpenSSH\ssh.exe").is_file()
}

fn identity(server: &Server) -> String {
    match ask(&Question::Connect(server.clone())).unwrap() {
        Answer::Identity { shown } => shown,
        other => panic!("{other:?}"),
    }
}

/// A server that the user has said yes to.
fn start() -> (SshServer, Server, Secret) {
    let running = SshServer::new();
    let server = server(ServerKind::Sftp, running.port);
    let secret = Secret::new(&server, SECRET);
    let shown = identity(&server);
    assert!(shown.starts_with("ecdsa-sha2-nistp256 SHA256:"), "{shown}");
    assert!(running.state.passwords.lock().unwrap().is_empty(), "nothing is sent to a server we do not know");
    (running, Server { identity: Some(shown), ..server }, secret)
}

#[test]
fn everything_works() {
    if !has_ssh() {
        return;
    }
    let (running, server, _secret) = start();
    assert_eq!(connect(&server).unwrap(), "home");
    cases::everything(&server, "");
    running.state.is_slow.store(true, SeqCst);
    cases::stopped(&server, "", 6 << 20);
    assert!(running.state.logins.load(SeqCst) < 12, "connections are used again");
}

#[test]
fn another_identity_is_never_let_in() {
    if !has_ssh() {
        return;
    }
    let (running, server, _secret) = start();
    connect(&server).unwrap();
    let sent = running.state.passwords.lock().unwrap().len();
    running.change_identity();
    let shown = identity(&server);
    assert_ne!(Some(&shown), server.identity.as_ref());
    // A connection from before still talks to the old one, so another entry is asked, as after a start of the app.
    let again = Server { name: "Again".into(), ..server.clone() };
    let list = Question::List { server: again.clone(), folder: String::new() };
    assert_eq!(ask(&list), Err("identity_changed".into()));
    assert_eq!(running.state.passwords.lock().unwrap().len(), sent, "no password goes to the other one");
    // The user says yes to it.
    connect(&Server { identity: Some(shown), ..server }).unwrap();
}

#[test]
fn a_file_that_was_cut_off_goes_on() {
    if !has_ssh() {
        return;
    }
    let (running, server, _secret) = start();
    let here = Folder::new();
    let all = bytes(9 << 20);
    let file = here.write("large.bin", &all);
    for step in [
        copy(End::Here(file.clone()), there("large.bin")),
        copy(there("large.bin"), End::Here(here.0.join("down.bin"))),
    ] {
        running.state.starts.lock().unwrap().clear();
        running.state.cut_after.store(6 << 20, SeqCst);
        work(&server, step).unwrap();
        let starts = running.state.starts.lock().unwrap();
        assert_eq!(starts.iter().filter(|start| **start == 0).count(), 1, "the beginning is not sent again");
    }
    assert!(running.state.root.read("large.bin") == all && here.read("down.bin") == all);
    assert_eq!(running.state.root.all(), ["large.bin"]);
}

#[test]
fn links_are_never_followed_in_circles() {
    if !has_ssh() {
        return;
    }
    let (running, server, _secret) = start();
    running.state.root.write("a/file", b"1");
    running.state.links.lock().unwrap().insert("a/circle".into(), "a".into());
    running.state.links.lock().unwrap().insert("a/link".into(), "a/file".into());
    let found = list(&server, "a").unwrap();
    assert!(found.iter().filter(|entry| entry.is_link).count() == 2);
    let here = Folder::new();
    let copied = work(&server, copy(there("a"), End::Here(here.0.join("a"))));
    assert_eq!(copied, Err("link_left_out".into()));
    assert_eq!(here.all(), ["a/", "a/file", "a/link"]);
    // Deleting takes the link and not what it points to.
    running.state.root.write("b/file", b"2");
    running.state.links.lock().unwrap().insert("a/other".into(), "b".into());
    work(&server, Step::Delete { server: 0, path: "a".into() }).unwrap();
    assert_eq!(running.state.root.all(), ["b/", "b/file"]);
}

#[test]
fn what_a_chosen_link_points_to_stays() {
    if !has_ssh() {
        return;
    }
    let (running, server, _secret) = start();
    running.state.root.write("b/file", b"2");
    // As on a real server: opening the link leads into the folder.
    let link = Junction::new(&running.state.root.0, "x", "b");
    running.state.links.lock().unwrap().insert("x".into(), "b".into());
    let here = Folder::new();
    let moved = Step::Copy { from: there("x"), to: End::Here(here.0.join("x")), replace: false, moving: true };
    assert_eq!(work(&server, moved), Err("link_left_out".into()));
    assert_eq!((running.state.root.read("b/file"), here.all()), (b"2".to_vec(), Vec::<String>::new()));

    // The same from here to there, with a junction.
    here.write("b/file", b"3");
    let _junction = Junction::new(&here.0, "x", "b");
    let moved = Step::Copy { from: End::Here(here.0.join("x")), to: there("new"), replace: false, moving: true };
    assert_eq!(work(&server, moved), Err("link_left_out".into()));
    assert_eq!(here.read("b/file"), b"3");

    // A copy brings what is behind the link.
    work(&server, copy(there("x"), End::Here(here.0.join("copy")))).unwrap();
    assert_eq!(here.read("copy/file"), b"2");

    // Deleting takes only the link.
    work(&server, Step::Delete { server: 0, path: "x".into() }).unwrap();
    drop(link);
    assert!(!running.state.links.lock().unwrap().contains_key("x"));
    assert_eq!(running.state.root.read("b/file"), b"2");
}

#[test]
fn a_key_signs_in_and_its_password_comes_from_windows() {
    if !has_ssh() {
        return;
    }
    let (running, server, secret) = start();
    drop(secret);
    assert_eq!(connect_code(&server), "needs_password");
    let folder = Folder::new();
    for (name, lock) in [("100% plain", ""), ("locked", SECRET)] {
        let path = make_key(&folder, name, lock);
        let public = std::fs::read_to_string(path.with_extension("pub")).unwrap();
        *running.state.known_key.lock().unwrap() = Some(decode_base64(public.split(' ').nth(1).unwrap()));
        let server = Server { key: Some(path), ..server.clone() };
        if !lock.is_empty() {
            assert_eq!(connect_code(&server), "needs_password");
        }
        let _secret = (!lock.is_empty()).then(|| Secret::new(&server, SECRET));
        connect(&server).unwrap();
        if !lock.is_empty() {
            let _secret = Secret::new(&server, "wrong");
            assert_eq!(connect_code(&server), "wrong_password");
        }
        *running.state.known_key.lock().unwrap() = None;
        assert_eq!(connect_code(&server), "key_refused");
    }
    assert!(running.state.passwords.lock().unwrap().is_empty());
}

#[test]
fn a_wrong_password_is_told() {
    if !has_ssh() {
        return;
    }
    let (running, server, secret) = start();
    drop(secret);
    let _secret = Secret::new(&server, "wrong");
    assert_eq!(connect_code(&server), "wrong_password");
    assert_eq!(*running.state.passwords.lock().unwrap(), ["wrong"], "one try, so that nobody is locked out");
}

fn connect_code(server: &Server) -> String {
    connect(server).unwrap_err()
}

fn make_key(folder: &Folder, name: &str, lock: &str) -> PathBuf {
    let path = folder.0.join(name);
    let program = backend_system::shell::system_folder().join(r"OpenSSH\ssh-keygen.exe");
    let made = Command::new(program).args(["-q", "-t", "ed25519", "-C", "test", "-N", lock, "-f"]).arg(&path).status();
    assert!(made.unwrap().success());
    path
}

fn decode_base64(text: &str) -> Vec<u8> {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let text = text.trim().trim_end_matches('=');
    let bits = text.bytes().map(|byte| letters.iter().position(|letter| *letter == byte).unwrap());
    let bits: String = bits.map(|value| format!("{value:06b}")).collect();
    let bytes = bits.as_bytes().as_chunks::<8>().0.iter().map(|bits| std::str::from_utf8(bits).unwrap());
    bytes.map(|bits| u8::from_str_radix(bits, 2).unwrap()).collect()
}

/// Run it alone and with `--release`.
#[test]
#[ignore = "measures time"]
fn speed() {
    let (_running, server, _secret) = start();
    connect(&server).unwrap();
    let here = Folder::new();
    let size = 100;
    let file = here.write("large.bin", &bytes(size << 20));
    let timed = |name: &str, step| {
        let started = std::time::Instant::now();
        work(&server, step).unwrap();
        println!("{name}: {:.0} MB/s", size as f64 / started.elapsed().as_secs_f64());
    };
    timed("up", copy(End::Here(file), there("large.bin")));
    timed("down", copy(there("large.bin"), End::Here(here.0.join("down.bin"))));
    for number in 0..300 {
        here.write(&format!("many/{number}.txt"), b"small");
    }
    let started = std::time::Instant::now();
    work(&server, copy(End::Here(here.0.join("many")), there("many"))).unwrap();
    println!("300 small files: {:?}", started.elapsed());
}
