//! Updates from a server on this PC, with the real plugin. This program starts itself again as the plugin, and as
//! the setup of a new version. Nothing asks GitHub.
#![allow(clippy::unwrap_used, clippy::panic)]

mod server;
#[path = "../../../system/tests/unit/security/signer.rs"]
mod signer;

use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use backend_engine::{
    Engine, Running,
    updates::{Update, UpdateKey, UpdateNews, UpdateState, Updates},
};
use backend_system::security::hash;
use plugin_api::Plugin;
use server::{Page, Server};
use signer::Signer;

const NEW: &str = "9.0.0";
const SETUP: &str = "Undofold-9.0.0-x64-setup.exe";
const SIGNED: &str = "/r/latest/download/update-x64.txt";

type Test = fn(&Place);

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    if arguments.iter().any(|argument| argument == "/UPDATE") {
        let setup = env::current_exe().unwrap();
        return fs::write(setup.with_file_name("setup ran"), arguments.join(" ")).unwrap();
    }
    if arguments.get(1).is_some_and(|argument| argument == "plugin") {
        let port = arguments[2].parse().unwrap();
        let server = plugin_updater::Server { host: "127.0.0.1", port, is_secure: false, releases: "/r" };
        return plugin_updater::run(Box::leak(Box::new(server))).unwrap();
    }
    let tests: [(&str, Test); 12] = [
        ("found_fetched_and_started", found_fetched_and_started),
        ("the_same_or_an_older_version_is_nothing_new", the_same_or_an_older_version_is_nothing_new),
        ("an_old_file_does_not_hide_a_newer_version", an_old_file_does_not_hide_a_newer_version),
        ("a_wrong_signature_counts_for_nothing", a_wrong_signature_counts_for_nothing),
        ("half_a_download_leaves_nothing", half_a_download_leaves_nothing),
        ("another_file_of_the_same_size_is_refused", another_file_of_the_same_size_is_refused),
        ("a_setup_changed_on_the_disk_never_starts", a_setup_changed_on_the_disk_never_starts),
        ("a_download_can_be_stopped", a_download_can_be_stopped),
        ("trouble_has_a_name", trouble_has_a_name),
        ("what_did_not_install_is_told_once", what_did_not_install_is_told_once),
        ("once_a_day_is_enough", once_a_day_is_enough),
        ("without_a_key_or_a_plugin_nothing_happens", without_a_key_or_a_plugin_nothing_happens),
    ];
    for (name, test) in tests {
        let place = Place::new(name);
        test(&place);
        println!("test {name} ... ok");
    }
}

/// The app's data in a folder of its own, a server, and the owner who signs.
struct Place {
    data: PathBuf,
    server: Server,
    owner: Signer,
}

impl Place {
    fn new(name: &str) -> Self {
        let data = env::temp_dir().join(format!("undofold-updates-{}-{name}", std::process::id()));
        fs::create_dir(&data).unwrap();
        Self { data, server: Server::start(), owner: Signer::new() }
    }

    /// The app in version `own`.
    fn app(&self, own: &str) -> Updates {
        self.app_with(own, self.server.port, Some(&self.owner), || true)
    }

    fn app_with(&self, own: &str, port: u16, owner: Option<&Signer>, can_replace: fn() -> bool) -> Updates {
        let program = env::current_exe().unwrap();
        let plugin = Plugin::at(program, vec![self.data.clone().into(), "plugin".into(), port.to_string().into()]);
        let key = owner.map(|owner| UpdateKey::read(&owner.public()).unwrap());
        Updates::with(&self.data, Some(plugin), key, own, can_replace)
    }

    /// Puts a version on the server, with this program as its setup.
    fn release(&self) -> Vec<u8> {
        let setup = fs::read(env::current_exe().unwrap()).unwrap();
        // As GitHub does it: the address without a version leads to the newest one, and files are elsewhere.
        self.server.put(SIGNED, Page::Moved("/r/download/v9.0.0/update-x64.txt".into()));
        self.server.put("/r/download/v9.0.0/update-x64.txt", Page::Moved("/files/1".into()));
        self.server.put("/files/1", Page::Whole(self.owner.release(NEW, &setup).into()));
        self.server.put(&setup_path(), Page::Moved("/files/2".into()));
        self.server.put("/files/2", Page::Whole(setup.clone()));
        setup
    }

    fn sign(&self, version: &str, setup: &[u8]) {
        self.server.put(SIGNED, Page::Whole(self.owner.release(version, setup).into()));
    }

    fn setup(&self) -> PathBuf {
        self.data.join("updates").join(SETUP)
    }

    /// What lies in the folder of updates.
    fn files(&self) -> Vec<String> {
        let Ok(files) = fs::read_dir(self.data.join("updates")) else { return Vec::new() };
        let mut files: Vec<_> = files.map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        files.sort();
        files
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // A setup that just ended may be held for a moment.
        for _ in 0..100 {
            if fs::remove_dir_all(&self.data).is_ok() || !self.data.exists() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn setup_path() -> String {
    format!("/r/download/v{NEW}/{SETUP}")
}

fn look(app: &Updates) -> Result<Option<Update>, &'static str> {
    app.look().unwrap().next_blocking().unwrap()
}

fn known(app: &Updates) -> Option<Update> {
    app.known().unwrap().next_blocking().unwrap()
}

/// Everything a job says, until its end.
fn all(job: std::io::Result<Running<UpdateNews>>) -> Vec<UpdateNews> {
    let job = job.unwrap();
    std::iter::from_fn(|| job.next_blocking()).collect()
}

fn found_fetched_and_started(place: &Place) {
    let setup = place.release();
    let app = place.app("0.1.0");
    assert_eq!(known(&app), None);
    let found = look(&app).unwrap().unwrap();
    assert_eq!((found.version.as_str(), found.bytes, found.state), (NEW, setup.len() as u64, UpdateState::Found));
    assert!(found.page.ends_with("/undofold/releases/tag/v9.0.0"));

    let operations = Engine::new(&place.data).operations;
    assert_eq!(all(app.install(&operations)), [UpdateNews::Failed("not_fetched")]);
    let news = all(app.fetch());
    assert_eq!(news.last(), Some(&UpdateNews::Done), "{news:?}");
    assert_eq!(fs::read(place.setup()).unwrap(), setup);
    // Also after the app was closed and opened again.
    assert_eq!(known(&place.app("0.1.0")).unwrap().state, UpdateState::Fetched);

    assert_eq!(all(app.install(&operations)), [UpdateNews::Done]);
    let ran = place.data.join(r"updates\setup ran");
    let started = Instant::now();
    while !fs::read_to_string(&ran).is_ok_and(|words| !words.is_empty()) {
        assert!(started.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(fs::read_to_string(&ran).unwrap(), "/SILENT /SUPPRESSMSGBOXES /NORESTART /UPDATE");

    // Nothing in the questions tells one user from another, or which version they have.
    for asked in place.server.asked() {
        let lines: Vec<_> = asked.lines().skip(1).map(|line| line.split(':').next().unwrap()).collect();
        assert!(lines.iter().all(|name| ["User-Agent", "Host", "Connection"].contains(name)), "{asked}");
        assert!(asked.contains("User-Agent: Undofold\n") && !asked.contains("0.1.0"), "{asked}");
    }
    let log = fs::read_to_string(place.data.join(r"logs\updater.log")).unwrap_or_default();
    assert!(!log.contains(SETUP));
}

fn the_same_or_an_older_version_is_nothing_new(place: &Place) {
    for version in [NEW, "8.9.9"] {
        place.sign(version, b"setup");
        let app = place.app(NEW);
        assert_eq!(look(&app), Ok(None));
        assert_eq!(all(app.fetch()), [UpdateNews::Failed("nothing_new")]);
        assert_eq!(all(app.install(&Engine::new(&place.data).operations)), [UpdateNews::Failed("nothing_new")]);
    }
}

fn an_old_file_does_not_hide_a_newer_version(place: &Place) {
    let app = place.app("0.1.0");
    place.sign("0.3.0", b"setup");
    assert_eq!(look(&app).unwrap().unwrap().version, "0.3.0");
    // Rightly signed once, and shown again by somebody who wants us to stay behind.
    place.sign("0.2.0", b"setup");
    assert_eq!(look(&app).unwrap().unwrap().version, "0.3.0");
}

fn a_wrong_signature_counts_for_nothing(place: &Place) {
    let app = place.app("0.1.0");
    let stranger = Signer::new().release(NEW, b"setup");
    let changed = place.owner.release("8.0.0", b"setup").replace("8.0.0", NEW);
    for text in [stranger.into_bytes(), changed.into_bytes(), b"<html>".to_vec(), Vec::new()] {
        place.server.put(SIGNED, Page::Whole(text));
        assert_eq!(look(&app), Err("not_signed"));
        assert_eq!((known(&app), place.files()), (None, Vec::new()));
    }
    // Somebody changes the file on the disk, too.
    fs::create_dir_all(place.data.join("updates")).unwrap();
    fs::write(place.data.join(r"updates\newest.txt"), Signer::new().release(NEW, b"setup")).unwrap();
    assert_eq!(known(&app), None);
}

fn half_a_download_leaves_nothing(place: &Place) {
    let setup = place.release();
    let app = place.app("0.1.0");
    look(&app).unwrap();
    place.server.put(&setup_path(), Page::Half(setup.clone(), setup.len() / 2));
    assert_eq!(all(app.fetch()).last(), Some(&UpdateNews::Failed("cut_off")));
    assert_eq!(place.files(), ["newest.txt"]);
    // More than was signed is no better.
    place.server.put(&setup_path(), Page::Whole([setup.as_slice(), b"!"].concat()));
    assert_eq!(all(app.fetch()).last(), Some(&UpdateNews::Failed("too_big")));
    assert_eq!((place.files(), known(&app).unwrap().state), (vec!["newest.txt".into()], UpdateState::Found));
    // The next time it works.
    place.server.put(&setup_path(), Page::Whole(setup));
    assert_eq!(all(app.fetch()).last(), Some(&UpdateNews::Done));
}

fn another_file_of_the_same_size_is_refused(place: &Place) {
    place.sign(NEW, b"setup");
    let app = place.app("0.1.0");
    look(&app).unwrap();
    place.server.put(&setup_path(), Page::Whole(b"virus".to_vec()));
    assert_eq!(all(app.fetch()).last(), Some(&UpdateNews::Failed("not_signed")));
    assert_eq!(place.files(), ["newest.txt"]);
}

fn a_setup_changed_on_the_disk_never_starts(place: &Place) {
    let setup = place.release();
    let app = place.app("0.1.0");
    look(&app).unwrap();
    all(app.fetch());
    let mut changed = setup;
    *changed.last_mut().unwrap() ^= 1;
    fs::write(place.setup(), changed).unwrap();
    assert_eq!(all(app.install(&Engine::new(&place.data).operations)), [UpdateNews::Failed("not_signed")]);
    assert_eq!(place.files(), ["newest.txt"]);
}

fn a_download_can_be_stopped(place: &Place) {
    let setup = place.release();
    let app = place.app("0.1.0");
    look(&app).unwrap();
    place.server.put(&setup_path(), Page::Hangs(setup.clone()));
    let part = place.data.join(r"updates\part");
    let job = app.fetch().unwrap();
    let started = Instant::now();
    while !part.exists() {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(10));
    }
    drop(job);
    while part.exists() {
        assert!(started.elapsed() < Duration::from_secs(12));
        thread::sleep(Duration::from_millis(10));
    }
    // The next one does not wait for the one that hangs.
    place.server.put(&setup_path(), Page::Whole(setup));
    assert_eq!(all(app.fetch()).last(), Some(&UpdateNews::Done));
    assert!(started.elapsed() < Duration::from_secs(20));
}

fn trouble_has_a_name(place: &Place) {
    let app = place.app("0.1.0");
    assert_eq!(look(&app), Err("no_release"));
    place.server.put(SIGNED, Page::Status(503));
    assert_eq!(look(&app), Err("refused"));
    place.server.put(SIGNED, Page::Whole(vec![b'a'; 5000]));
    assert_eq!(look(&app), Err("too_big"));
    // Nobody listens there.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert_eq!(look(&place.app_with("0.1.0", closed, Some(&place.owner), || true)), Err("offline"));
}

fn what_did_not_install_is_told_once(place: &Place) {
    let app = place.app("0.1.0");
    let after_start = |app: &Updates| app.after_start().unwrap().next_blocking().unwrap();
    assert_eq!(after_start(&app), None);
    let setup = place.release();
    look(&app).unwrap();
    all(app.fetch());
    all(app.install(&Engine::new(&place.data).operations));
    // The old version runs again, so the setup did not work. It can be tried again.
    assert_eq!(after_start(&app).as_deref(), Some(NEW));
    assert_eq!(after_start(&app), None);
    assert_eq!(fs::metadata(place.setup()).unwrap().len(), setup.len() as u64);
    all(app.install(&Engine::new(&place.data).operations));
    // This time the new one runs. Its setup is not needed any more, once it has ended.
    let started = Instant::now();
    while place.setup().exists() {
        assert_eq!(after_start(&place.app(NEW)), None);
        assert!(started.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(50));
    }
}

fn once_a_day_is_enough(place: &Place) {
    place.sign("0.1.0", b"setup");
    let app = place.app("0.1.0");
    let look_again = || app.look_again().unwrap().next_blocking();
    assert_eq!(look_again(), Some(Ok(None)));
    assert_eq!((look_again(), place.server.asked().len()), (None, 1));
    let newest = fs::File::options().write(true).open(place.data.join(r"updates\newest.txt")).unwrap();
    let days = |days: u64| Duration::from_secs(days * 24 * 60 * 60);
    for at in [std::time::SystemTime::now() - days(2), std::time::SystemTime::now() + days(2)] {
        newest.set_modified(at).unwrap();
        assert_eq!(look_again(), Some(Ok(None)));
    }
    assert_eq!(place.server.asked().len(), 3);
}

fn without_a_key_or_a_plugin_nothing_happens(place: &Place) {
    place.release();
    let app = place.app_with("0.1.0", place.server.port, None, || true);
    assert!(!app.are_possible());
    assert_eq!(look(&app), Err("no_key"));
    assert_eq!(place.server.asked(), Vec::<String>::new());
    let key = UpdateKey::read(&place.owner.public());
    let none = Plugin::at(Path::new("C:/no such program.exe").into(), Vec::new());
    let app = Updates::with(&place.data, Some(none), key, "0.1.0", || true);
    assert_eq!(look(&app), Err("plugin_missing"));
    // A copy from the zip shows the page instead.
    let zip = place.app_with("0.1.0", place.server.port, Some(&place.owner), || false);
    assert_eq!(look(&zip).unwrap().unwrap().state, UpdateState::OnItsPage);
    all(zip.fetch());
    assert_eq!(all(zip.install(&Engine::new(&place.data).operations)), [UpdateNews::Failed("not_fetched")]);
}
