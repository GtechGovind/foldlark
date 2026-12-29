//! Both sides of Quick Share against each other, inside this PC.

use std::{
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use plugin_api::sharing::{Kind, Known, Met, Nearby, Request, Step};

use super::{
    channel::Channel,
    offline::Chunk,
    seal::Side,
    sharing::{Item, Sharing},
    wire::Wire,
    *,
};
use crate::{
    crypto::sha256,
    desk::Desk,
    files::{Code, Kept, look},
    test_place::{TestPlace, noise},
};

struct Receiving<'a> {
    desk: &'a Desk,
    events: Receiver<Nearby>,
    address: SocketAddr,
    stop: &'a AtomicBool,
}

/// Runs `test` while this PC can receive.
fn receiving(into: &Path, test: impl FnOnce(&Receiving)) {
    receiving_as(into, Desk::default(), &[], test);
}

/// The same with a memory, and with devices that are known.
fn receiving_as(into: &Path, desk: Desk, known: &[Known], test: impl FnOnce(&Receiving)) {
    let (stop, (send, events)) = (AtomicBool::new(false), channel());
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    struct Stop<'a>(&'a AtomicBool);
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    thread::scope(|threads| {
        let (desk, stop) = (&desk, &stop);
        threads.spawn(move || {
            let tell = move |event| _ = send.send(event);
            let stopped = || stop.load(Ordering::Relaxed).then_some("cancelled");
            super::listen(&listener, &Host { into, known: Some(known), desk, tell: &tell, stopped: &stopped }).unwrap();
        });
        let _stop = Stop(stop);
        test(&Receiving { desk, events, address, stop });
    });
}

impl Receiving<'_> {
    fn request(&self) -> Request {
        let Nearby::Request(request) = self.events.recv_timeout(Duration::from_secs(30)).unwrap() else { panic!() };
        request
    }

    fn ending(&self) -> Step {
        loop {
            match self.events.recv_timeout(Duration::from_secs(30)).unwrap() {
                Nearby::Receiving { step: Step::Moving { .. }, .. } => {}
                Nearby::Receiving { step, .. } => return step,
                other => panic!("{other:?}"),
            }
        }
    }

    /// Sends in the background, and gives the steps with the end.
    fn send(
        &self,
        items: Vec<PathBuf>,
        stop: &'static AtomicBool,
    ) -> thread::JoinHandle<(Vec<Step>, Result<(), Code>)> {
        let to = there(self.address, false, None);
        thread::spawn(move || send_to(&to, &items, &[], stop))
    }

    /// A device that does what the test wants, after the safe connection and the greeting.
    fn talk(&self, items: &[Item]) -> Channel {
        self.talk_as(items, None)
    }

    fn talk_as(&self, items: &[Item], known: Option<&[Known]>) -> Channel {
        let mut wire = Wire(TcpStream::connect(self.address).unwrap());
        wire.write(&offline::request("ABCD", "x", &Me::new("Odd phone").unwrap().description, 1)).unwrap();
        let secrets = handshake::client(&mut wire).unwrap();
        wire.write(&offline::response(true)).unwrap();
        assert!(super::send::read_response(&mut wire).unwrap());
        let channel = Channel::new(wire, secrets, Side::Client).unwrap();
        super::send::greet(&channel, Side::Client, known, &|| false).unwrap();
        channel.say(sharing::introduction(items)).unwrap();
        channel
    }
}

fn send_to(to: &Peer, items: &[PathBuf], known: &[Known], stop: &AtomicBool) -> (Vec<Step>, Result<(), Code>) {
    let files = look(items, &|| false).unwrap();
    let steps = Mutex::new(Vec::new());
    let result = send(&Order {
        to,
        me: &Me::new("Phone").unwrap(),
        files: &files,
        known: Some(known),
        key: Some(vec![1; 32]),
        stopped: &|| stop.load(Ordering::Relaxed),
        tell: &|step| steps.lock().unwrap().push(step),
    });
    (steps.into_inner().unwrap(), result)
}

fn there(address: SocketAddr, is_ours: bool, known: Option<String>) -> Peer {
    Peer { name: "Desk".into(), address, is_ours, known }
}

/// A way to `to` that breaks after so many bytes from the one who sends. Counts them.
fn breaking(to: SocketAddr, after: usize) -> (SocketAddr, thread::JoinHandle<usize>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let way = thread::spawn(move || {
        let mut from = listener.accept().unwrap().0;
        let mut to = TcpStream::connect(to).unwrap();
        let (mut back, mut answers) = (from.try_clone().unwrap(), to.try_clone().unwrap());
        thread::spawn(move || _ = io::copy(&mut answers, &mut back));
        let (mut count, mut buffer) = (0, vec![0; 64 * 1024]);
        while count < after {
            match from.read(&mut buffer) {
                Ok(got @ 1..) if to.write_all(&buffer[..got]).is_ok() => count += got,
                _ => break,
            }
        }
        let _ = (from.shutdown(Shutdown::Both), to.shutdown(Shutdown::Both));
        count
    });
    (address, way)
}

static NEVER: AtomicBool = AtomicBool::new(false);

fn is_empty_soon(place: &TestPlace) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while !place.names().is_empty() && Instant::now() < end {
        thread::sleep(Duration::from_millis(20));
    }
    place.names().is_empty()
}

#[test]
fn files_arrive_after_a_yes_and_both_show_the_same_code() {
    let (from, into) = (TestPlace::new("from"), TestPlace::new("into"));
    let photo = noise(2, 3_000_001);
    into.write("photo.jpg", b"mine");
    let items = [from.write("photo.jpg", &photo), from.write("empty", b""), from.write("f/x.txt", b"x")];
    let items = [&items[..2], &[from.join("f")]].concat();
    receiving(&into, |here| {
        let sending = here.send(items, &NEVER);
        let request = here.request();
        assert_eq!((request.from.as_str(), request.kind, request.count), ("Phone", Kind::Computer, 3));
        assert_eq!(request.names, ["photo.jpg", "empty", "f.zip"]);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(into.names(), ["photo.jpg"], "nothing is saved before the answer");
        here.desk.answer(request.id, true);
        let (steps, result) = sending.join().unwrap();
        assert_eq!(result, Ok(()));
        assert_eq!(steps[0], Step::Waiting { code: request.code, met: Met::Stranger });
        assert!(matches!(steps.last(), Some(Step::Moving { done, total }) if done == total));
        assert_eq!(here.ending(), Step::Done { files: 3, first: Some(into.join("photo (2).jpg")) });
    });
    assert_eq!(into.names(), ["empty", "f.zip", "photo (2).jpg", "photo.jpg"]);
    assert!(fs::read(into.join("photo (2).jpg")).unwrap() == photo);
}

#[test]
fn a_no_is_told_to_the_other_side() {
    let (from, into) = (TestPlace::new("from"), TestPlace::new("into"));
    receiving(&into, |here| {
        let sending = here.send(vec![from.write("a", b"1")], &NEVER);
        here.desk.answer(here.request().id, false);
        assert_eq!(sending.join().unwrap().1, Err("refused"));
        assert_eq!(here.ending(), Step::Failed("refused".into()));
    });
    assert!(into.names().is_empty());
}

#[test]
fn whoever_stops_it_the_other_side_knows_and_nothing_stays() {
    static STOP: AtomicBool = AtomicBool::new(false);
    let (from, into) = (TestPlace::new("from"), TestPlace::new("into"));
    let film = from.write("film.mkv", &noise(3, 400_000_000));
    receiving(&into, |here| {
        let begin = |stop| {
            let sending = here.send(vec![film.clone()], stop);
            let request = here.request();
            here.desk.answer(request.id, true);
            assert!(matches!(here.events.recv().unwrap(), Nearby::Receiving { step: Step::Moving { .. }, .. }));
            (sending, request.id)
        };
        // The one who sends.
        let (sending, _) = begin(&STOP);
        STOP.store(true, Ordering::Relaxed);
        assert_eq!(sending.join().unwrap().1, Err("cancelled"));
        assert_eq!(here.ending(), Step::Failed("cancelled_there".into()));
        assert!(is_empty_soon(&into));
        // The one who receives.
        let (sending, id) = begin(&NEVER);
        here.desk.answer(id, false);
        assert_eq!(here.ending(), Step::Failed("cancelled".into()));
        assert_eq!(sending.join().unwrap().1, Err("cancelled_there"));
        assert!(is_empty_soon(&into));
        // This PC is no longer visible.
        let (sending, _) = begin(&NEVER);
        here.stop.store(true, Ordering::Relaxed);
        assert!(sending.join().unwrap().1.is_err());
        assert!(matches!(here.ending(), Step::Failed(_)));
    });
    assert!(into.names().is_empty());
}

#[test]
fn a_device_that_does_not_keep_to_the_rules_gets_nothing_saved() {
    let into = TestPlace::new("rules");
    let item = |size| Item { payload: 5, name: r"..\..\evil.bat".into(), size, is_file: true, token: None };
    let part = |payload, total, offset, last, size| offline::Chunk {
        payload,
        is_file: true,
        total,
        offset,
        last,
        body: vec![1; size],
    };
    receiving(&into, |here| {
        // Sends before the answer.
        let channel = here.talk(&[item(10)]);
        assert_eq!(here.request().names, ["evil.bat"]);
        channel.send(&part(5, 10, 0, true, 10)).unwrap();
        assert_eq!(here.ending(), Step::Failed("damaged".into()));
        drop(channel);
        let wrong: [&[Chunk]; 6] = [
            // More than it said, a gap, a payload nobody knows, another size, too little, and a file twice.
            &[part(5, 10, 0, false, 11)],
            &[part(5, 10, 3, false, 1)],
            &[part(6, 10, 0, false, 1)],
            &[part(5, 11, 0, false, 1)],
            &[part(5, 10, 0, true, 9)],
            &[part(5, 10, 0, false, 4), part(5, 10, 0, false, 4)],
        ];
        for chunks in wrong {
            let channel = here.talk(&[item(10)]);
            here.desk.answer(here.request().id, true);
            super::send::wait(&channel, Duration::from_secs(5), &|| false, |message| {
                matches!(message, Sharing::Response(sharing::Answer::Accept, _)).then_some(())
            })
            .unwrap();
            chunks.iter().for_each(|chunk| channel.send(chunk).unwrap());
            assert_eq!(here.ending(), Step::Failed("damaged".into()));
            assert!(is_empty_soon(&into));
        }
        // Nothing to save, and more than fits.
        for (items, answer) in [(vec![], sharing::Answer::Unsupported), (vec![item(1 << 60)], sharing::Answer::NoRoom)]
        {
            let channel = here.talk(&items);
            let got = super::send::wait(&channel, Duration::from_secs(5), &|| false, |message| match message {
                Sharing::Response(answer, _) => Some(answer),
                _ => None,
            });
            assert_eq!(got, Ok(answer));
        }
        assert!(here.events.try_recv().is_err());
    });
}

#[test]
fn random_guests_do_no_harm() {
    let (from, into) = (TestPlace::new("from"), TestPlace::new("random"));
    receiving(&into, |here| {
        for seed in 0..40 {
            let mut wire = Wire(TcpStream::connect(here.address).unwrap());
            if seed % 2 == 0 {
                let _ = wire.write(&offline::request("ABCD", "x", &noise(seed, 40), 1));
            }
            let _ = wire.write(&noise(seed, 500));
        }
        // One who says nothing does not keep others out.
        let _silent = TcpStream::connect(here.address).unwrap();
        let sending = here.send(vec![from.write("a", b"1")], &NEVER);
        here.desk.answer(here.request().id, true);
        assert_eq!(sending.join().unwrap().1, Ok(()));
    });
    assert_eq!(into.names(), ["a"]);
}

#[test]
fn nobody_there_is_said_at_once() {
    let place = TestPlace::new("gone");
    let file = place.write("a", b"1");
    let address = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let to = there(address, false, None);
    assert_eq!(send_to(&to, &[file], &[], &NEVER).1, Err("not_reachable"));
}

#[test]
fn two_pcs_with_the_app_know_each_other_after_both_kept_the_key() {
    let (from, into) = (TestPlace::new("from"), TestPlace::new("into"));
    let file = from.write("a", b"1");
    let once = |mine: &[Known], theirs: &[Known], claimed: Option<String>| {
        let mut met = None;
        receiving_as(&into, Desk::default(), theirs, |here| {
            let to = there(here.address, true, claimed.clone());
            thread::scope(|threads| {
                let sending = threads.spawn(|| send_to(&to, std::slice::from_ref(&file), mine, &NEVER));
                if claimed.is_some() && theirs.is_empty() {
                    assert_eq!(sending.join().unwrap(), (vec![], Err("handshake_failed")));
                    return;
                }
                let request = here.request();
                here.desk.answer(request.id, true);
                let (steps, result) = sending.join().unwrap();
                assert_eq!(result, Ok(()));
                let Step::Waiting { code, met: sent } = steps[0].clone() else { panic!() };
                assert_eq!(code, request.code);
                met = Some((sent, request.met));
            });
        });
        met
    };
    let Some((Met::New(mine), Met::New(theirs))) = once(&[], &[], None) else { panic!() };
    let (mine, theirs) = ([mine], [theirs]);
    let (id, other) = (mine[0].id.clone(), theirs[0].id.clone());
    let known = Some((Met::Known(id.clone()), Met::Known(other.clone())));
    assert_eq!(once(&mine, &theirs, None), known);
    assert_eq!(once(&mine, &theirs, Some(id.clone())), known);
    // It does not matter who sends.
    assert_eq!(once(&theirs, &mine, Some(other)), known.map(|(one, two)| (two, one)));
    // Kept on one side only, somebody else under that name, or this PC itself.
    assert!(matches!(once(&mine, &[], None), Some((Met::New(_), Met::New(_)))));
    assert!(matches!(once(&[], &theirs, None), Some((Met::New(_), Met::New(_)))));
    assert!(matches!(once(&mine, &mine, None), Some((Met::New(_), Met::New(_)))));
    assert_eq!(once(&mine, &[], Some(id)), None);
}

#[test]
fn after_a_break_only_the_rest_is_sent() {
    let (from, into, data) = (TestPlace::new("from"), TestPlace::new("into"), TestPlace::new("data"));
    let film = noise(4, 40_000_000);
    let items = [from.write("small", b"1"), from.write("film.mkv", &film), from.write("last", b"3")];
    receiving_as(&into, Desk::new(Kept::new(&data)), &[], |here| {
        let send = |after| {
            let (address, way) = breaking(here.address, after);
            let to = there(address, true, None);
            let items = items.clone();
            let sending = thread::spawn(move || send_to(&to, &items, &[], &NEVER));
            here.desk.answer(here.request().id, true);
            let ending = here.ending();
            (sending.join().unwrap(), ending, way.join().unwrap())
        };
        let ((_, result), ending, _) = send(25_000_000);
        assert_eq!((result, ending), (Err("can_go_on"), Step::Failed("can_go_on".into())));
        assert_eq!(into.names(), ["film.mkv.part", "small"]);
        let arrived = fs::metadata(into.join("film.mkv.part")).unwrap().len();
        assert!(arrived > 15_000_000, "{arrived}");

        let ((steps, result), ending, sent) = send(usize::MAX);
        assert_eq!(result, Ok(()));
        assert!(matches!(steps[1], Step::Moving { done, .. } if done == arrived + 1), "{:?}", steps[1]);
        assert!((sent as u64) < 40_500_000 - arrived, "{sent}");
        assert_eq!(ending, Step::Done { files: 3, first: Some(into.join("small")) });
        assert_eq!(into.names(), ["film.mkv", "last", "small"]);
        assert!(fs::read(into.join("film.mkv")).unwrap() == film);

        // A file that was changed meanwhile begins again.
        assert_eq!(send(25_000_000).0.1, Err("can_go_on"));
        from.write("film.mkv", b"another film");
        assert_eq!(send(usize::MAX).0.1, Ok(()));
        assert_eq!(fs::read(into.join("film (2).mkv")).unwrap(), b"another film");
    });
}

#[test]
fn a_file_that_changes_before_the_yes_is_not_mixed_with_the_old_one() {
    let (from, into, data) = (TestPlace::new("from"), TestPlace::new("into"), TestPlace::new("data"));
    let film = from.write("film.mkv", &noise(4, 40_000_000));
    receiving_as(&into, Desk::new(Kept::new(&data)), &[], |here| {
        let begin = |address| {
            let (to, items) = (there(address, true, None), vec![film.clone()]);
            thread::spawn(move || send_to(&to, &items, &[], &NEVER).1)
        };
        let sending = begin(breaking(here.address, 25_000_000).0);
        here.desk.answer(here.request().id, true);
        assert_eq!((sending.join().unwrap(), here.ending()), (Err("can_go_on"), Step::Failed("can_go_on".into())));
        let sending = begin(here.address);
        let request = here.request();
        from.write("film.mkv", &noise(5, 40_000_000));
        here.desk.answer(request.id, true);
        assert_eq!(sending.join().unwrap(), Err("file_changed"));
        assert_eq!(here.ending(), Step::Failed("cancelled_there".into()));
    });
    assert!(into.names().is_empty(), "the old start is of no use any more");
}

#[test]
fn trying_again_ends_the_old_connection_and_goes_on_from_there() {
    let (from, into, data) = (TestPlace::new("from"), TestPlace::new("into"), TestPlace::new("data"));
    let film = noise(4, 40_000_000);
    let path = from.write("film.mkv", &film);
    receiving_as(&into, Desk::new(Kept::new(&data)), &[], |here| {
        // A sender that has gone without a word: the line is still open.
        let file = look(std::slice::from_ref(&path), &|| false).unwrap().remove(0);
        let token = file.token(&[1; 32], "Desk");
        let item = Item { payload: 5, name: "film.mkv".into(), size: file.size, is_file: true, token };
        let channel = here.talk_as(&[item], Some(&[]));
        here.desk.answer(here.request().id, true);
        // Progress is told only now and then.
        thread::sleep(Duration::from_millis(200));
        let body = film[..500_000].to_vec();
        channel.send(&Chunk { payload: 5, is_file: true, total: file.size, offset: 0, last: false, body }).unwrap();
        assert!(matches!(
            here.events.recv().unwrap(),
            Nearby::Receiving { step: Step::Moving { done: 500_000, .. }, .. }
        ));

        let to = there(here.address, true, None);
        let sending = thread::spawn(move || send_to(&to, &[path], &[], &NEVER));
        here.desk.answer(here.request().id, true);
        let (steps, result) = sending.join().unwrap();
        assert_eq!(result, Ok(()));
        assert!(matches!(steps[1], Step::Moving { done: 500_000, .. }), "{:?}", steps[1]);
        assert_eq!(here.ending(), Step::Failed("can_go_on".into()));
        assert!(matches!(here.ending(), Step::Done { files: 1, .. }));
    });
    assert_eq!(into.names(), ["film.mkv"]);
    assert!(fs::read(into.join("film.mkv")).unwrap() == film);
}

/// Run it with `--ignored`, best as a release build.
#[test]
#[ignore = "writes 2 GB"]
fn a_gigabyte_arrives_the_same() {
    let (from, into) = (TestPlace::new("large"), TestPlace::new("large-into"));
    let bytes = noise(8, 1 << 30);
    let film = from.write("film.mkv", &bytes);
    receiving(&into, |here| {
        let sending = here.send(vec![film], &NEVER);
        here.desk.answer(here.request().id, true);
        let start = Instant::now();
        assert_eq!(sending.join().unwrap().1, Ok(()));
        println!("quick share: {:?}", start.elapsed());
        let Step::Done { first: Some(path), .. } = here.ending() else { panic!() };
        assert_eq!(sha256(&fs::read(path).unwrap()).unwrap(), sha256(&bytes).unwrap());
    });
}
