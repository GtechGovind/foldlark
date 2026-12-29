//! Plays the phone: a small browser that talks to the page over this PC's own address.

use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr},
    path::Path,
    sync::mpsc::{Receiver, channel},
};

use plugin_api::sharing::{Request, Step};
use serde_json::Value;

use super::*;
use crate::test_place::{TestPlace, noise};

struct Pc<'a> {
    desk: &'a Desk,
    events: Receiver<Nearby>,
    stop: &'a AtomicBool,
    address: SocketAddr,
    key: String,
    phone: Ipv4Addr,
}

struct Answer {
    status: u16,
    head: String,
    body: Vec<u8>,
}

/// Opens a page and runs `test` as the phone.
fn with_page(items: Vec<PathBuf>, into: &Path, test: impl FnOnce(&mut Pc)) {
    let (desk, stop, (send, events)) = (Desk::default(), AtomicBool::new(false), channel());
    let listener = door::open(Ipv4Addr::LOCALHOST).unwrap();
    let address = listener.local_addr().unwrap();
    thread::scope(|threads| {
        let (desk, stop) = (&desk, &stop);
        let page = threads.spawn(move || {
            let tell = move |event| _ = send.send(event);
            let stopped = || stop.load(Ordering::Relaxed);
            serve(&listener, Order { items, into: into.into(), desk, tell: &tell, stopped: &stopped })
        });
        struct Stop<'a>(&'a AtomicBool);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let _stop = Stop(stop);
        let mut pc = Pc { desk, events, stop, address, key: String::new(), phone: Ipv4Addr::LOCALHOST };
        let Nearby::Page(shown) = pc.event() else { panic!() };
        assert_eq!((shown.open_for, shown.picture.len()), (600, 33));
        pc.key = shown.address.strip_prefix(&format!("http://{address}/")).unwrap().into();
        test(&mut pc);
        stop.store(true, Ordering::Relaxed);
        page.join().unwrap().unwrap();
    });
}

impl Pc<'_> {
    fn event(&self) -> Nearby {
        self.events.recv_timeout(Duration::from_secs(30)).unwrap()
    }

    /// The next event that is not only progress.
    fn ending(&self) -> Step {
        loop {
            match self.event() {
                Nearby::Giving(Step::Moving { .. }) | Nearby::Receiving { step: Step::Moving { .. }, .. } => {}
                Nearby::Giving(step) | Nearby::Receiving { step, .. } => return step,
                other => panic!("{other:?}"),
            }
        }
    }

    fn request(&self) -> Request {
        let Nearby::Request(request) = self.event() else { panic!() };
        request
    }

    /// Asks for a part of the first file, and gives the answer when it is wanted.
    fn part(&self, range: &str) -> impl FnOnce() -> Vec<u8> + Send + use<> {
        let head = self.head("GET", "/file/0", &format!("Range: bytes={range}\r\n"));
        let socket = self.connect(&head);
        move || read(socket).body
    }

    fn connect(&self, head: &str) -> TcpStream {
        // Any address that starts with 127 is this PC, so there can be several phones.
        let socket = connect_from(self.phone, self.address);
        (&socket).write_all(head.as_bytes()).unwrap();
        socket
    }

    fn head(&self, method: &str, path: &str, more: &str) -> String {
        format!(
            "{method} /{}{path} HTTP/1.1\r\nHost: {}\r\nUser-Agent: Test iPhone\r\n{more}\r\n",
            self.key, self.address
        )
    }

    fn call(&self, method: &str, path: &str, more: &str, body: &[u8]) -> Answer {
        let more = if body.is_empty() { more.into() } else { format!("{more}Content-Length: {}\r\n", body.len()) };
        let mut socket = self.connect(&self.head(method, path, &more));
        let _ = socket.write_all(body);
        read(socket)
    }

    fn json(&self, method: &str, path: &str, body: &str) -> Value {
        let answer = self.call(method, path, "", body.as_bytes());
        assert_eq!(answer.status, 200);
        serde_json::from_slice(&answer.body).unwrap()
    }

    /// Scans the code.
    fn open(&mut self) -> Value {
        assert_eq!(self.call("GET", "", "", b"").status, 200);
        let page = self.json("POST", "/open", "");
        let Nearby::Opened { by, code } = self.event() else { panic!() };
        assert_eq!((by.as_str(), code.as_str()), ("iPhone", page["code"].as_str().unwrap()));
        self.key = page["pass"].as_str().unwrap().into();
        page
    }
}

fn connect_from(from: Ipv4Addr, to: SocketAddr) -> TcpStream {
    use std::os::windows::io::{FromRawSocket, RawSocket};
    use windows::Win32::Networking::WinSock::*;
    if from == Ipv4Addr::LOCALHOST {
        return TcpStream::connect(to).unwrap();
    }
    let SocketAddr::V4(to) = to else { panic!() };
    // SAFETY: the socket is ours and becomes a TcpStream, which closes it.
    unsafe {
        let socket = socket(i32::from(AF_INET.0), SOCK_STREAM, 0).unwrap();
        let place = |address: Ipv4Addr, port: u16| SOCKADDR_IN {
            sin_family: AF_INET,
            sin_port: port.to_be(),
            sin_addr: IN_ADDR { S_un: IN_ADDR_0 { S_addr: u32::from(address).to_be() } },
            ..Default::default()
        };
        let (from, to) = (place(from, 0), place(*to.ip(), to.port()));
        assert_eq!(bind(socket, (&raw const from).cast(), 16), 0);
        assert_eq!(connect(socket, (&raw const to).cast(), 16), 0);
        TcpStream::from_raw_socket(socket.0 as RawSocket)
    }
}

fn read(mut socket: TcpStream) -> Answer {
    // Reads as much at once as a browser does.
    let (mut bytes, mut buffer) = (Vec::new(), vec![0; 1 << 20]);
    while let Ok(got @ 1..) = socket.read(&mut buffer) {
        bytes.extend_from_slice(&buffer[..got]);
    }
    let Some(end) = bytes.windows(4).position(|four| four == b"\r\n\r\n") else {
        return Answer { status: 0, head: String::new(), body: bytes };
    };
    let head = String::from_utf8(bytes[..end].to_vec()).unwrap();
    Answer { status: head[9..12].parse().unwrap(), head, body: bytes.split_off(end + 4) }
}

#[test]
fn the_phone_gets_the_files_and_nobody_else_does() {
    let (place, into) = (TestPlace::new("give"), TestPlace::new("into"));
    let photo = noise(5, 700_000);
    let items =
        [place.write("Ünsere 'Reise'.jpg", &photo), place.write("empty.txt", b""), place.write("f/a.txt", b"a")];
    let items = [&items[..2], &[place.join("f")]].concat();
    with_page(items, &into, |pc| {
        // Without the code there is nothing, also not with the right start of it.
        let secret = std::mem::take(&mut pc.key);
        for wrong in ["", "favicon.ico", &secret[..21], "AAAAAAAAAAAAAAAAAAAAAA"] {
            pc.key = wrong.into();
            assert_eq!(pc.call("GET", "", "", b"").status, 403);
            assert_eq!(pc.call("GET", "/file/0", "", b"").status, 403);
            assert_eq!(pc.call("POST", "/open", "", b"").status, 403);
        }
        pc.key = secret.clone();
        // Looking at the page does not use the code up, so a preview of the camera does no harm.
        let page = pc.call("GET", "", "", b"");
        assert!(page.status == 200 && page.head.contains("Content-Security-Policy: default-src 'none'"));
        let text = String::from_utf8(page.body).unwrap();
        assert!(text.contains("Files for you") && !text.contains("{once}") && !text.contains("{kind}"));
        assert_eq!(pc.call("GET", "/file/0", "", b"").status, 410);

        let page = pc.open();
        assert_eq!(page["give"]["files"][0]["name"], "Ünsere 'Reise'.jpg");
        assert_eq!(
            (&page["give"]["files"][2]["name"], &page["give"]["all"]["name"]),
            (&"f.zip".into(), &"files.zip".into())
        );
        // The code was used. The pass works only for the phone that got it.
        let pass = std::mem::replace(&mut pc.key, secret);
        for phone in [[127, 0, 0, 1], [127, 0, 0, 9]] {
            pc.phone = phone.into();
            let late = pc.call("GET", "", "", b"");
            assert!(late.status == 410 && String::from_utf8(late.body).unwrap().contains("data-kind=\"used\""));
            assert_eq!(pc.call("POST", "/open", "", b"").status, 410);
        }
        pc.key = pass;
        assert_eq!(pc.call("GET", "/file/0", "", b"").status, 403);
        pc.phone = Ipv4Addr::LOCALHOST;
        // A web page that points its own name at this PC.
        let trick = format!("GET /{} HTTP/1.1\r\nHost: evil.example\r\n\r\n", pc.key);
        assert_eq!(read(pc.connect(&trick)).status, 403);

        assert_eq!(pc.json("POST", "/open", "")["pass"], pc.key);
        assert_eq!(pc.call("GET", "/file/99", "", b"").status, 404);
        assert_eq!(pc.call("PUT", "/file/0", "", b"x").status, 404);
        let whole = pc.call("GET", "/file/0", "", b"");
        assert!(whole.body == photo && whole.head.contains("filename*=UTF-8''%C3%9Cnsere%20%27Reise%27.jpg"));
        let part = pc.call("GET", "/file/0", "Range: bytes=699990-\r\n", b"");
        assert!(part.status == 206 && part.body == photo[699_990..]);
        assert!(part.head.contains("Content-Range: bytes 699990-699999/700000"));
        assert_eq!(pc.call("GET", "/file/0", "Range: bytes=700000-\r\n", b"").status, 416);
        assert!(pc.call("HEAD", "/file/0", "", b"").body.is_empty());
        assert!(pc.call("GET", "/file/1", "", b"").body.is_empty());
        let zip = pc.call("GET", "/file/2", "Range: bytes=5-\r\n", b"");
        assert!(zip.status == 200 && zip.body.starts_with(b"PK"));
        assert_eq!(pc.ending(), Step::Done { files: 3, first: None });
    });
}

#[test]
fn the_phone_may_think_between_two_files() {
    let (place, into) = (TestPlace::new("pause"), TestPlace::new("into"));
    with_page(vec![place.write("a", b"1"), place.write("b", b"2")], &into, |pc| {
        pc.open();
        assert_eq!(pc.call("GET", "/file/0", "", b"").body, b"1");
        thread::sleep(Duration::from_secs(6));
        assert_eq!(pc.call("GET", "/file/1", "", b"").body, b"2");
        assert_eq!(pc.ending(), Step::Done { files: 2, first: None });
    });
}

#[test]
fn one_zip_with_everything_counts_as_everything() {
    let (place, into) = (TestPlace::new("zip"), TestPlace::new("into"));
    with_page(vec![place.write("a", b"1"), place.write("b", b"2")], &into, |pc| {
        pc.open();
        assert!(pc.call("GET", "/file/2", "", b"").body.starts_with(b"PK"));
        assert_eq!(pc.ending(), Step::Done { files: 2, first: None });
    });
}

#[test]
fn a_download_that_breaks_off_is_told_and_can_go_on() {
    let (place, into) = (TestPlace::new("break"), TestPlace::new("into"));
    let film = noise(6, 60_000_000);
    with_page(vec![place.write("film.mp4", &film)], &into, |pc| {
        pc.open();
        let mut socket = pc.connect(&pc.head("GET", "/file/0", ""));
        socket.read_exact(&mut vec![0; 1_000_000]).unwrap();
        drop(socket);
        assert_eq!(pc.ending(), Step::Failed("connection_lost".into()));
        // In three parts at the same time, as phones do.
        let parts = ["0-19999999", "20000000-39999999", "40000000-"].map(|range| thread::spawn(pc.part(range)));
        assert!(parts.map(|part| part.join().unwrap()).concat() == film);
        assert_eq!(pc.ending(), Step::Done { files: 1, first: None });
    });
}

#[test]
fn the_phone_sends_files_after_a_yes() {
    let into = TestPlace::new("take");
    into.write("a.txt", b"mine");
    with_page(vec![], &into, |pc| {
        let page = pc.open();
        assert_eq!(page["give"], Value::Null);
        assert_eq!(pc.json("GET", "/state", "")["state"], "none");
        // Nothing before the offer, and nothing before the answer.
        assert_eq!(pc.call("PUT", "/file/0", "", b"hello").status, 409);
        let offer = r#"[{"name":"..\\..\\a.txt","size":5},{"name":"b","size":0}]"#;
        assert_eq!(pc.json("POST", "/offer", offer)["state"], "waiting");
        assert_eq!(pc.call("POST", "/offer", "", offer.as_bytes()).status, 409);
        let request = pc.request();
        assert_eq!((request.from.as_str(), request.kind, request.count, request.bytes), ("iPhone", Kind::Phone, 2, 5));
        assert_eq!((request.code.as_str(), &request.names[0]), (page["code"].as_str().unwrap(), &"a.txt".to_owned()));
        assert_eq!(pc.call("PUT", "/file/0", "", b"hello").status, 409);
        assert_eq!(into.names(), ["a.txt"]);

        pc.desk.answer(request.id, true);
        assert_eq!(pc.json("GET", "/state", "")["state"], "yes");
        // Another size than it said, a file that was not announced, and the same one twice.
        assert_eq!(pc.call("PUT", "/file/0", "", b"hello!").status, 409);
        assert_eq!(pc.call("PUT", "/file/2", "", b"hello").status, 409);
        assert_eq!(pc.json("PUT", "/file/0", "hello")["state"], "yes");
        assert_eq!(pc.call("PUT", "/file/0", "", b"hello").status, 409);
        let last = pc.call("PUT", "/file/1", "Content-Length: 0\r\n", b"");
        assert_eq!(last.body, br#"{"state":"done"}"#);
        assert_eq!(pc.ending(), Step::Done { files: 2, first: Some(into.join("a (2).txt")) });
        assert_eq!(fs::read(into.join("a (2).txt")).unwrap(), b"hello");
        assert_eq!(fs::read(into.join("a.txt")).unwrap(), b"mine");

        // The same phone may send more, and the user may say no.
        assert_eq!(pc.json("POST", "/offer", offer)["state"], "waiting");
        let request = pc.request();
        pc.desk.answer(request.id, false);
        assert_eq!(pc.ending(), Step::Failed("refused".into()));
        assert_eq!(pc.json("GET", "/state", "")["state"], "refused");
        assert_eq!(pc.json("POST", "/offer", r#"[{"name":"a","size":9000000000000000000}]"#)["state"], "disk_full");
        for wrong in ["", "x", "{}", r#"[{"name":"a","size":-1}]"#, r#"[{"name":5,"size":1}]"#] {
            assert_eq!(pc.call("POST", "/offer", "", wrong.as_bytes()).status, 400, "{wrong}");
        }
        assert_eq!(into.names().len(), 3);
    });
}

#[test]
fn an_upload_that_ends_early_leaves_nothing_and_both_sides_know() {
    let into = TestPlace::new("lost");
    with_page(vec![], &into, |pc| {
        pc.open();
        let begin = |pc: &Pc| {
            assert_eq!(pc.json("POST", "/offer", r#"[{"name":"film","size":10000000}]"#)["state"], "waiting");
            let request = pc.request();
            pc.desk.answer(request.id, true);
            let mut socket = pc.connect(&pc.head("PUT", "/file/0", "Content-Length: 10000000\r\n"));
            socket.write_all(&[1; 3_000_000]).unwrap();
            while into.names().is_empty() {
                thread::sleep(LOOK);
            }
            (request.id, socket)
        };
        // The user of the phone stops it.
        let (_, socket) = begin(pc);
        assert_eq!(pc.json("POST", "/cancel", "")["state"], "cancelled_there");
        assert_eq!(pc.ending(), Step::Failed("cancelled_there".into()));
        drop(socket);

        // The user of the PC stops it.
        let (id, _socket) = begin(pc);
        pc.desk.answer(id, false);
        assert_eq!(pc.ending(), Step::Failed("cancelled".into()));
        assert_eq!(pc.json("GET", "/state", "")["state"], "cancelled");

        // The page closes in the middle.
        drop(_socket);
        while !into.names().is_empty() {
            thread::sleep(LOOK);
        }
        let _socket = begin(pc);
        pc.stop.store(true, Ordering::Relaxed);
        let start = Instant::now();
        assert!(matches!(pc.ending(), Step::Failed(_)));
        assert!(start.elapsed() < Duration::from_secs(3));
    });
    assert!(into.names().is_empty());
}

#[test]
fn an_upload_goes_on_after_a_break() {
    let into = TestPlace::new("again");
    let film = noise(7, 9_000_000);
    with_page(vec![], &into, |pc| {
        pc.open();
        let nothing = pc.json("GET", "/file/0", "");
        assert_eq!((&nothing["state"], &nothing["have"]), (&"none".into(), &0.into()));
        let offer = format!(r#"[{{"name":"film","size":{}}},{{"name":"b","size":1}}]"#, film.len());
        pc.json("POST", "/offer", &offer);
        pc.desk.answer(pc.request().id, true);
        let put = |start: usize, count: usize| {
            let more = format!("Upload-Offset: {start}\r\nContent-Length: {}\r\n", film.len() - start);
            let mut socket = pc.connect(&pc.head("PUT", "/file/0", &more));
            socket.write_all(&film[start..start + count]).unwrap();
            socket
        };
        // The PC did not notice yet that this one is gone.
        let old = put(0, 4_000_000);
        while into.names().is_empty() {
            thread::sleep(LOOK);
        }
        let have = |pc: &Pc| pc.json("GET", "/file/0", "")["have"].as_u64().unwrap() as usize;
        let first = have(pc);
        assert!(first <= 4_000_000);
        drop(old);
        drop(put(first, 3_000_000));
        // The page waits too. Until then the PC may not even have seen that connection.
        thread::sleep(Duration::from_millis(500));
        let second = have(pc);
        assert!(second >= first);
        // Only from exactly there.
        for wrong in [0, second + 1] {
            let more = format!("Upload-Offset: {wrong}\r\n");
            assert_eq!(
                pc.call("PUT", "/file/0", &more, &film[wrong..]).status,
                if wrong == second { 200 } else { 409 }
            );
        }
        let rest = pc.call("PUT", "/file/0", &format!("Upload-Offset: {second}\r\n"), &film[second..]);
        assert_eq!(rest.body, br#"{"state":"yes"}"#);
        assert_eq!(pc.json("GET", "/file/0", "")["whole"], true);
        assert_eq!(pc.json("PUT", "/file/1", "x")["state"], "done");
        assert_eq!(pc.ending(), Step::Done { files: 2, first: Some(into.join("film")) });
        assert!(fs::read(into.join("film")).unwrap() == film);
    });
}

#[test]
fn the_page_closes_when_its_time_is_over() {
    let (desk, tell) = (Desk::default(), |_| {});
    let gate = Gate::new().unwrap();
    let listener = door::open(Ipv4Addr::LOCALHOST).unwrap();
    listener.set_nonblocking(true).unwrap();
    let into = TestPlace::new("time");
    let side = Side::Take(Take::new(&desk, &tell, into.to_path_buf(), &gate.code).into());
    let shop = Shop { gate: &gate, host: listener.local_addr().unwrap().to_string(), side, tell: &tell };
    let start = Instant::now();
    welcome(&listener, &shop, &|| false, Duration::from_millis(200));
    assert!((200..2000).contains(&start.elapsed().as_millis()));
}

#[test]
fn many_connections_do_not_keep_the_phone_out() {
    let (place, into) = (TestPlace::new("many"), TestPlace::new("into"));
    with_page(vec![place.write("a", b"1")], &into, |pc| {
        pc.phone = [127, 0, 0, 7].into();
        let _open: Vec<_> = (0..40).map(|_| pc.connect("GET")).collect();
        pc.phone = Ipv4Addr::LOCALHOST;
        pc.open();
        assert_eq!(pc.call("GET", "/file/0", "", b"").body, b"1");
    });
}

/// 1 GB each way. Run it with `--ignored`, best as a release build.
#[test]
#[ignore = "writes 3 GB"]
fn a_gigabyte_arrives_the_same_both_ways() {
    let (place, into) = (TestPlace::new("large"), TestPlace::new("large-into"));
    let bytes = noise(9, 1 << 30);
    let film = place.write("film.mkv", &bytes);
    let digest = crate::crypto::sha256(&bytes).unwrap();
    with_page(vec![film], &into, |pc| {
        pc.open();
        let start = Instant::now();
        let got = pc.call("GET", "/file/0", "", b"").body;
        println!("to the phone: {:?}", start.elapsed());
        assert_eq!(crate::crypto::sha256(&got).unwrap(), digest);
        assert_eq!(pc.ending(), Step::Done { files: 1, first: None });
    });
    with_page(vec![], &into, |pc| {
        pc.open();
        pc.json("POST", "/offer", &format!(r#"[{{"name":"film.mkv","size":{}}}]"#, bytes.len()));
        pc.desk.answer(pc.request().id, true);
        let start = Instant::now();
        assert_eq!(pc.call("PUT", "/file/0", "", &bytes).body, br#"{"state":"done"}"#);
        println!("from the phone: {:?}", start.elapsed());
        let Step::Done { first: Some(path), .. } = pc.ending() else { panic!() };
        assert_eq!(crate::crypto::sha256(&fs::read(path).unwrap()).unwrap(), digest);
    });
}
