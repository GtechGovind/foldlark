//! The app's side and the real program together, inside this PC.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "a test may stop at the first surprise")]

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Once,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use backend_engine::{
    Engine, Running,
    sharing::{Device, Kind, Met, Nearby, Request, Step},
};

struct Place {
    root: PathBuf,
    engine: Engine,
}

impl Place {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        static PROGRAM: Once = Once::new();
        // The app looks for its plugins beside itself.
        PROGRAM.call_once(|| {
            let beside = std::env::current_exe().unwrap().with_file_name("undofold-sharing.exe");
            fs::copy(env!("CARGO_BIN_EXE_undofold-sharing"), beside).unwrap();
            // SAFETY: every test comes through here before it starts a thread that reads it.
            unsafe { std::env::set_var("UNDOFOLD_SHARING_TEST", "1") };
        });
        let name = format!("sharing-app-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(name);
        fs::create_dir_all(root.join("in")).unwrap();
        Self { engine: Engine::new(&root.join("data")), root }
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.root.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn inbox(&self) -> PathBuf {
        self.root.join("in")
    }

    fn saved(&self) -> Vec<String> {
        let names = fs::read_dir(self.inbox()).unwrap();
        let mut names: Vec<_> = names.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    fn log(&self) -> String {
        backend_core::logs::flush(Duration::from_secs(1));
        let files = fs::read_dir(self.root.join("data/logs")).unwrap();
        files.map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap()).collect()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The first event that `find` wants.
fn until<T: Send + 'static, F>(events: &Running<T>, mut find: impl FnMut(T) -> Option<F>) -> F {
    loop {
        if let Some(found) = find(events.next_blocking().expect("it ended too early")) {
            return found;
        }
    }
}

fn request(event: Nearby) -> Option<Request> {
    match event {
        Nearby::Request(request) => Some(request),
        _ => None,
    }
}

fn ending(event: Nearby) -> Option<Step> {
    match event {
        Nearby::Receiving { step, .. } if !matches!(step, Step::Moving { .. }) => Some(step),
        _ => None,
    }
}

fn answer(place: &Place, request: &Request, accept: bool) {
    let answering = place.engine.sharing.answer(request.id, accept).unwrap();
    assert_eq!(answering.next_blocking(), None);
}

#[test]
fn files_go_from_the_app_to_a_device_and_into_the_app() {
    let place = Place::new();
    let nearby = place.engine.sharing.nearby(place.inbox(), true).unwrap();
    let device = until(&nearby, |event| match event {
        Nearby::Devices(mut devices) => devices.pop(),
        _ => None,
    });
    assert_eq!(device.kind, Kind::Computer);
    let items = vec![place.file("one.txt", b"1"), place.file("two.bin", &[7; 2_000_000])];
    let sending = place.engine.sharing.send(device.clone(), items.clone()).unwrap();
    let Some(Step::Waiting { code, met }) = sending.next_blocking() else { panic!() };
    let asked = until(&nearby, request);
    assert_eq!((asked.code.as_str(), asked.count, asked.bytes), (code.as_str(), 2, 2_000_001));
    assert!(place.saved().is_empty());
    assert!(matches!((&met, &asked.met), (Met::New(one), Met::New(other)) if one != other));
    answer(&place, &asked, true);
    until(&sending, |step| matches!(step, Step::Done { files: 2, .. }).then_some(()));
    assert_eq!(until(&nearby, ending), Step::Done { files: 2, first: Some(place.inbox().join("one.txt")) });
    assert_eq!(place.saved(), ["one.txt", "two.bin"]);

    // Nobody can reach this PC once the panel is closed.
    drop(nearby);
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let sending = place.engine.sharing.send(device.clone(), items.clone()).unwrap();
        let step = sending.next_blocking().unwrap();
        if step == Step::Failed("not_reachable".into()) {
            break;
        }
        assert!(Instant::now() < end, "{step:?}");
        thread::sleep(Duration::from_millis(100));
    }
}

/// This PC sends to itself, so it keeps both halves.
#[test]
fn a_remembered_device_is_seen_and_proves_who_it_is() {
    let place = Place::new();
    let sharing = &place.engine.sharing;
    let one = |event| match event {
        Nearby::Devices(mut devices) => devices.pop(),
        _ => None,
    };
    let send = |nearby: &Running<Nearby>| {
        let device = until(nearby, one);
        let sending = sharing.send(device.clone(), vec![place.file("a", b"1")]).unwrap();
        let asked = until(nearby, request);
        answer(&place, &asked, true);
        let mut here = None;
        until(&sending, |step| match step {
            Step::Waiting { met, .. } => {
                here = Some(met);
                None
            }
            step => matches!(step, Step::Done { .. }).then_some(()),
        });
        (device, here.unwrap(), asked.met)
    };
    let nearby = || sharing.nearby(place.inbox(), true).unwrap();
    let (stranger, Met::New(one_half), Met::New(other_half)) = send(&nearby()) else { panic!() };
    assert_eq!(stranger.known, None);
    let ids = [one_half.id.clone(), other_half.id.clone()];
    assert_eq!(sharing.remember(one_half, "One".into()).unwrap().next_blocking(), None);
    // With only its own half it does not know itself.
    let alone = send(&nearby());
    assert_eq!(sharing.remember(other_half, "Other".into()).unwrap().next_blocking(), None);
    let both = send(&nearby());
    // Somebody else took the place of the chosen device.
    let now = nearby();
    let wrong = Device { known: Some("somebody".into()), ..until(&now, one) };
    let refused = sharing.send(wrong, vec![place.file("b", b"1")]).unwrap().next_blocking();
    for id in &ids {
        assert_eq!(sharing.forget(id).unwrap().next_blocking(), None);
    }
    assert!(matches!(alone, (Device { known: None, .. }, Met::New(_), Met::New(_))), "{alone:?}");
    let known = Met::Known(ids[0].clone());
    assert_eq!((both.0.known, both.1, both.2), (Some(ids[0].clone()), known.clone(), known));
    assert_eq!(refused, Some(Step::Failed("handshake_failed".into())));
    assert!(matches!(send(&nearby()), (Device { known: None, .. }, Met::New(_), Met::New(_))));
}

#[test]
fn the_page_works_through_the_app_and_the_log_shows_it_without_names() {
    let place = Place::new();
    let _ = backend_core::logs::start_logging(&place.root.join("data/logs"), "test");
    let page = place.engine.sharing.page(vec![place.file("secret name.txt", b"hello")], place.inbox()).unwrap();
    let address = until(&page, |event| match event {
        Nearby::Page(page) => Some(page.address),
        _ => None,
    });
    // This one comes with Windows.
    let curl = |arguments: &[&str]| {
        let program = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32/curl.exe");
        let done = Command::new(program).args(["-s", "--noproxy", "*"]).args(arguments).output().unwrap();
        String::from_utf8(done.stdout).unwrap()
    };
    assert!(curl(&[&address]).contains("Files for you"));
    let opened = curl(&["-X", "POST", "-H", "Content-Length: 0", &format!("{address}/open")]);
    let pass = opened.split("\"pass\":\"").nth(1).unwrap().split('"').next().unwrap();
    let base = address.rsplit_once('/').unwrap().0;
    assert_eq!(curl(&[&format!("{base}/{pass}/file/0")]), "hello");
    until(&page, |event| matches!(event, Nearby::Giving(Step::Done { files: 1, .. })).then_some(()));
    drop(page);

    let missing = place.engine.sharing.page(vec![place.root.join("gone")], place.inbox()).unwrap();
    assert_eq!(missing.next_blocking(), Some(Nearby::Limited("not_found".into())));
    assert_eq!(missing.next_blocking(), None);
    let end = Instant::now() + Duration::from_secs(5);
    while !place.log().contains("share.page.failed") && Instant::now() < end {
        thread::sleep(Duration::from_millis(50));
    }
    let log = place.log();
    assert!(log.contains("share.page.start") && log.contains("share.page.failed"), "{log}");
    assert!(!log.contains("secret") && !log.contains("gone") && !log.contains(pass), "{log}");
}

#[test]
fn a_program_that_ends_loses_no_partial_file_and_comes_back() {
    let place = Place::new();
    let nearby = place.engine.sharing.nearby(place.inbox(), true).unwrap();
    let first = |event| match event {
        Nearby::Devices(mut devices) => devices.pop(),
        _ => None,
    };
    let device = until(&nearby, first);
    let program = program_of(&place);
    let film = place.file("film.mkv", &vec![1; 500_000_000]);
    let sending = place.engine.sharing.send(device, vec![film]).unwrap();
    let asked = until(&nearby, request);
    answer(&place, &asked, true);
    until(&nearby, |event| matches!(event, Nearby::Receiving { step: Step::Moving { .. }, .. }).then_some(()));
    assert!(Command::new("taskkill").args(["/F", "/PID", &program]).output().unwrap().status.success());
    assert_eq!(until(&nearby, ending), Step::Failed("connection_lost".into()));
    until(&sending, |step| matches!(step, Step::Failed(_)).then_some(()));
    // Windows removes it when it has cleaned up behind the program.
    let end = Instant::now() + Duration::from_secs(10);
    while !place.saved().is_empty() {
        assert!(Instant::now() < end, "{:?}", place.saved());
        thread::sleep(Duration::from_millis(50));
    }
    // Without the user doing anything.
    until(&nearby, first);
}

/// The number of the program that was started for this place, and no other.
fn program_of(place: &Place) -> String {
    let folder = place.root.file_name().unwrap().to_str().unwrap();
    let find = format!(
        "(Get-CimInstance Win32_Process -Filter \"Name='undofold-sharing.exe'\" | \
         Where-Object {{ $_.CommandLine -like '*{folder}*' }}).ProcessId"
    );
    let found = Command::new("powershell").args(["-NoProfile", "-Command", &find]).output().unwrap();
    String::from_utf8(found.stdout).unwrap().trim().parse::<u32>().unwrap().to_string()
}
