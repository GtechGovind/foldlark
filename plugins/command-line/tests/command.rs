//! Starts the real command. This program plays the app: no window ever opens.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Output},
    thread,
    time::{Duration, Instant},
};

use backend_system::shell::instance::{self, Ask, Start};

/// Set for the copy that plays the app. The value is how long it takes to start, in milliseconds.
const PLAYS_APP: &str = "LARK_TEST_PLAYS_APP";

type Test = fn(&Place);

fn main() {
    if let Ok(slow) = env::var(PLAYS_APP) {
        return play_app(Duration::from_millis(slow.parse().unwrap()));
    }
    let tests: [(&str, Test); 7] = [
        ("words_need_no_app", words_need_no_app),
        ("it_speaks_the_language_of_the_app", it_speaks_the_language_of_the_app),
        ("the_running_app_gets_the_question", the_running_app_gets_the_question),
        ("the_app_is_started_when_none_runs", the_app_is_started_when_none_runs),
        ("an_action_waits_for_the_app_and_runs_once", an_action_waits_for_the_app_and_runs_once),
        ("what_the_app_refuses_is_said", what_the_app_refuses_is_said),
        ("without_the_app_nothing_breaks", without_the_app_nothing_breaks),
    ];
    for (name, test) in tests {
        let place = Place::new(name);
        test(&place);
        println!("test {name} ... ok");
    }
}

/// Writes down what it is asked, until it has run an action.
fn play_app(slow: Duration) {
    // Whatever goes wrong in a test, nothing stays behind.
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(20));
        std::process::exit(1);
    });
    let instance::DataFolder { path: data, name, .. } = instance::data_folder();
    let mut heard = fs::File::options().create(true).append(true).open(data.join("heard.txt")).unwrap();
    let started: Vec<_> = env::args().skip(1).collect();
    writeln!(heard, "started {started:?} in {}", env::current_dir().unwrap().display()).unwrap();
    thread::sleep(slow);
    let Start::First(listener) = instance::start_or_hand_over(&name, &Ask::Ready) else { panic!("not the first") };
    // As when the first frame takes a while: the pipe is there, but nobody listens.
    thread::sleep(slow);
    let mut is_loading = true;
    listener.run(&mut |request| {
        writeln!(heard, "{:?}", request.ask).unwrap();
        match &request.ask {
            Ask::Run { action, .. } if action == "delete" => request.refuse("nothing_selected"),
            Ask::Run { .. } if std::mem::take(&mut is_loading) => request.refuse("loading"),
            Ask::Run { .. } => {
                assert!(request.accept());
                return false;
            }
            _ => assert!(request.accept()),
        }
        true
    });
}

/// A folder of its own, with the command and the app in it.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let folder = env::temp_dir().join(format!("undofold-command-test-{}-{name}", std::process::id()));
        fs::create_dir_all(folder.join("a b")).unwrap();
        fs::create_dir_all(folder.join("data")).unwrap();
        fs::write(folder.join(r"a b\file.txt"), "test").unwrap();
        fs::copy(env!("CARGO_BIN_EXE_undofold-command"), folder.join("undofold.com")).unwrap();
        fs::copy(env::current_exe().unwrap(), folder.join("undofold.exe")).unwrap();
        Self(folder)
    }

    fn program(&self, name: &str, slow: u32) -> Command {
        let mut program = Command::new(self.0.join(name));
        program.env(instance::DATA, self.0.join("data")).env(PLAYS_APP, slow.to_string()).current_dir(&self.0);
        program
    }

    /// Runs the command. `slow` is for an app that it starts.
    fn undofold(&self, slow: u32, arguments: &[&str]) -> Output {
        self.program("undofold.com", slow).args(arguments).output().unwrap()
    }

    fn start_app(&self) -> Child {
        let app = self.program("undofold.exe", 0).spawn().unwrap();
        self.until(|heard| heard.starts_with("started"));
        app
    }

    fn heard(&self) -> String {
        fs::read_to_string(self.0.join(r"data\heard.txt")).unwrap_or_default()
    }

    fn until(&self, done: impl Fn(&str) -> bool) {
        let started = Instant::now();
        while !done(&self.heard()) {
            assert!(started.elapsed() < Duration::from_secs(10), "{}", self.heard());
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn log(&self) -> String {
        fs::read_to_string(self.0.join(r"data\logs\command-line.log")).unwrap_or_default()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // A program that just ended may be held for a moment.
        for _ in 0..100 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn check(output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert_eq!(output.stderr.is_empty(), code == 0, "{output:?}");
}

fn events(log: &str) -> Vec<&str> {
    log.lines().filter_map(|line| line.split("\"event\":\"").nth(1)?.split('"').next()).collect()
}

fn asked(path: &Path, kind: &str) -> String {
    format!("{kind}({path:?})")
}

fn words_need_no_app(place: &Place) {
    let help = place.undofold(0, &["--help"]);
    check(&help, 0);
    assert!(String::from_utf8(help.stdout).unwrap().contains("--select"));
    let actions = String::from_utf8(place.undofold(0, &["--actions"]).stdout).unwrap();
    assert!(actions.lines().any(|line| line.starts_with("copy_path ") && line.ends_with("Copy path")), "{actions}");
    check(&place.undofold(0, &["--no-such-option"]), 2);
    check(&place.undofold(0, &["--run", "no_such_action"]), 2);
    let gone = place.undofold(0, &["gone"]);
    check(&gone, 3);
    assert!(String::from_utf8(gone.stderr).unwrap().contains("gone"));
    // Without a window there is nothing to run an action on, and none opens for it.
    check(&place.undofold(0, &["--run", "refresh"]), 4);
    assert_eq!(place.heard(), "");
}

fn it_speaks_the_language_of_the_app(place: &Place) {
    let says = |language: &str, words: &str| {
        fs::write(place.path(r"data\settings.json"), format!("{{\"language\": \"{language}\"}}")).unwrap();
        let help = String::from_utf8(place.undofold(0, &["--help"]).stdout).unwrap();
        assert!(help.contains(words), "{help}");
    };
    says("german", "Terminal.\n\n  undofold [Optionen]");
    says("english", "terminal.\n\n  undofold [options]");
    // A mistake in the file harms nothing and stays for the app to tell.
    says("no such language", "undofold [");
    assert_eq!(fs::read_dir(place.path("data")).unwrap().count(), 1);
}

fn the_running_app_gets_the_question(place: &Place) {
    let mut app = place.start_app();
    let (folder, file) = (place.path("a b"), place.path(r"a b\file.txt"));
    check(&place.undofold(0, &["a b"]), 0);
    // Not split by quotes, and with the slash that PowerShell adds.
    check(&place.undofold(0, &["--pane", "a", "b\\"]), 0);
    check(&place.undofold(0, &[r"a b\file.txt"]), 0);
    check(&place.undofold(0, &["-w"]), 0);
    check(&place.undofold(0, &["-t", r"/select,a b\file.txt", "--run", "go-home"]), 0);
    assert!(app.wait().unwrap().success());
    let heard = place.heard();
    let mut lines = heard.lines().skip(1);
    assert_eq!(lines.next().unwrap(), asked(&folder, "Folder"));
    assert_eq!(lines.next().unwrap(), format!("OpenIn {{ path: {folder:?}, select: false, place: OtherPane }}"));
    assert_eq!(lines.next().unwrap(), asked(&file, "Select"));
    assert_eq!(lines.next().unwrap(), "Window");
    assert_eq!(lines.next().unwrap(), format!("OpenIn {{ path: {file:?}, select: true, place: Tab }}"));
    assert_eq!(lines.next().unwrap(), "Ready");
    let run = format!("Run {{ action: \"go_home\", on: Some({file:?}) }}");
    assert_eq!(lines.collect::<Vec<_>>(), [&run, &run], "once refused, then done");
    let log = place.log();
    let ended = events(&log).into_iter().filter(|event| event.ends_with(".done")).collect::<Vec<_>>();
    assert_eq!(ended, [["cli.open.done"; 5].as_slice(), &["automation.run.done"]].concat());
    assert!(!log.contains("file.txt"));
}

fn the_app_is_started_when_none_runs(place: &Place) {
    let started = Instant::now();
    // This waits until nobody holds the output any more, or 20 seconds if the app got it.
    check(&place.undofold(1500, &["--select", r"a b\file.txt"]), 0);
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    place.until(|heard| heard.ends_with('\n'));
    let file = format!("/select,{}", place.path(r"a b\file.txt").display());
    // Not in the folder of the terminal, which could not be deleted then.
    let own = place.0.display();
    assert_eq!(place.heard().trim_end(), format!("started {:?} in {own}", [file]));
    // It ends once it is there and has run an action.
    while !place.undofold(0, &["--run", "go_home"]).status.success() {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(50));
    }
}

fn an_action_waits_for_the_app_and_runs_once(place: &Place) {
    check(&place.undofold(400, &["a b", "--run", "go_home"]), 0);
    let heard = place.heard();
    let runs = heard.lines().filter(|line| line.starts_with("Run")).count();
    assert_eq!(runs, 2, "once refused, then done: {heard}");
}

fn what_the_app_refuses_is_said(place: &Place) {
    let mut app = place.start_app();
    let refused = place.undofold(0, &["--run", "delete"]);
    check(&refused, 4);
    assert_eq!(String::from_utf8(refused.stderr).unwrap().trim_end(), "Select something first.");
    check(&place.undofold(0, &["--run", "go_home"]), 0);
    assert!(app.wait().unwrap().success());
    assert!(place.log().contains(r#""event":"automation.run.failed""#));
}

fn without_the_app_nothing_breaks(place: &Place) {
    fs::write(place.path("undofold.exe"), "not a program").unwrap();
    check(&place.undofold(0, &["a b"]), 1);
}
