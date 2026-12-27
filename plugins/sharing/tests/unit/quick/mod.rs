//! Both sides of Quick Share against each other, inside this PC.

use std::{
    fs,
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use plugin_api::sharing::{Kind, Nearby, Request, Step};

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
    files::{Code, look},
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
    let (desk, stop, (send, events)) = (Desk::default(), AtomicBool::new(false), channel());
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
            super::listen(&listener, into, desk, &tell, &|| stop.load(Ordering::Relaxed)).unwrap();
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
        let to = self.address;
        thread::spawn(move || {
            let files = look(&items, &|| false).unwrap();
            let steps = Mutex::new(Vec::new());
            let tell = |step| steps.lock().unwrap().push(step);
            let result = send(to, &Me::new("Phone").unwrap(), &files, &|| stop.load(Ordering::Relaxed), &tell);
            (steps.into_inner().unwrap(), result)
        })
    }

    /// A device that does what the test wants, after the safe connection and the greeting.
    fn talk(&self, items: &[Item]) -> Channel {
        let mut wire = Wire(TcpStream::connect(self.address).unwrap());
        wire.write(&offline::request("ABCD", "x", &Me::new("Odd phone").unwrap().description, 1)).unwrap();
        let secrets = handshake::client(&mut wire).unwrap();
        wire.write(&offline::response(true)).unwrap();
        assert!(super::send::read_response(&mut wire).unwrap());
        let channel = Channel::new(wire, secrets, Side::Client).unwrap();
        super::send::greet(&channel, &|| false).unwrap();
        channel.say(sharing::introduction(items)).unwrap();
        channel
    }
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
    let items = vec![from.write("photo.jpg", &photo), from.write("empty", b""), from.write("f/x.txt", b"x")];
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
        assert_eq!(steps[0], Step::Waiting { code: request.code });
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
    let item = |size| Item { payload: 5, name: r"..\..\evil.bat".into(), size, is_file: true };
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
                matches!(message, Sharing::Response(sharing::Answer::Accept)).then_some(())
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
                Sharing::Response(answer) => Some(answer),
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
    let files = look(&[place.write("a", b"1")], &|| false).unwrap();
    let address = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    assert_eq!(send(address, &Me::new("x").unwrap(), &files, &|| false, &|_| {}), Err("not_reachable"));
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
