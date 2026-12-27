//! A server with a certificate that nobody vouches for. Git brings the program that plays it. Without Git on this
//! PC there is nothing to test with, and this test passes.

use std::{
    net::{TcpListener, TcpStream},
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use backend_core::settings::{Server, ServerKind};

use crate::support::*;

const NO_WINDOW: u32 = 0x0800_0000;

#[test]
fn a_server_without_a_good_certificate_gets_nothing() {
    let places = [r"C:\Program Files\Git\mingw64\bin\openssl.exe", r"C:\Program Files\Git\usr\bin\openssl.exe"];
    let Some(openssl) = places.into_iter().find(|path| Path::new(path).is_file()) else { return };
    let here = Folder::new();
    let run = |arguments: &str| {
        let mut command = Command::new(openssl);
        command.args(arguments.split(' ')).current_dir(&here.0).creation_flags(NO_WINDOW);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    };
    let made = "req -x509 -newkey rsa:2048 -nodes -keyout key.pem -out cert.pem -days 2 -subj /CN=127.0.0.1";
    assert!(run(made).status().unwrap().success());
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut running =
        run(&format!("s_server -accept 127.0.0.1:{port} -cert cert.pem -key key.pem -www -quiet")).spawn().unwrap();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        thread::sleep(Duration::from_millis(20));
    }
    for kind in [ServerKind::WebDav, ServerKind::S3] {
        let server = Server { is_plain: false, ..server(kind, port) };
        let _secret = Secret::new(&server, SECRET);
        assert_eq!(connect(&server), Err("not_trusted".into()));
    }
    running.kill().unwrap();
    running.wait().unwrap();
}
