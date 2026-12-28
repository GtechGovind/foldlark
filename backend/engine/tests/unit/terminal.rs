//! With a real PowerShell, but never with its history: that file belongs to the user of this PC.

use std::{
    fs,
    time::{Duration, Instant},
};

use super::*;

/// A folder of its own under the system temp folder, removed at the end.
struct Folder(crate::free_folder::FreeFolder);

impl Folder {
    fn new(name: &str) -> Self {
        let path = crate::free_folder::free_folder(&format!("terminal-{name}"));
        Self(path)
    }

    fn make(&self, name: &str) -> PathBuf {
        let folder = self.0.join(name);
        fs::create_dir(&folder).unwrap();
        folder
    }
}

fn text(terminal: &Terminal) -> String {
    terminal.look(|screen| {
        let count = screen.history() + screen.size().1;
        (0..count).map(|at| screen.text(at, 0..usize::MAX) + "\n").collect()
    })
}

/// Waits for real programs, which take their time on a busy PC.
fn until(terminal: &Terminal, mut done: impl FnMut(&Terminal) -> bool) {
    let start = Instant::now();
    while !done(terminal) {
        assert!(start.elapsed() < Duration::from_secs(90), "{}", text(terminal));
        thread::sleep(Duration::from_millis(20));
    }
}

fn waits(terminal: &Terminal) -> bool {
    terminal.state().waits
}

#[test]
fn it_goes_along_only_while_nothing_runs_and_nothing_is_typed() {
    let folder = Folder::new("follow");
    let (one, two, three) = (folder.make("one"), folder.make("it's two"), folder.make("three"));
    // Wide enough for a whole path in one line.
    let (terminal, running) = open(&one, (240, 30), History::NotKept).unwrap();
    until(&terminal, waits);
    let went = |terminal: &Terminal, to: &Path| text(terminal).contains(&format!("PS {}>", to.display()));
    until(&terminal, |terminal| went(terminal, &one));
    terminal.follow(&two);
    until(&terminal, |terminal| waits(terminal) && went(terminal, &two));

    // Something runs that reads its input. It must not get our text.
    terminal.type_text("Read-Host 'name'\r");
    until(&terminal, |terminal| text(terminal).contains("name:"));
    terminal.follow(&three);
    terminal.type_text("nobody\r");
    until(&terminal, |terminal| waits(terminal) && went(terminal, &three));
    assert!(text(&terminal).lines().any(|line| line == "nobody"), "{}", text(&terminal));

    // Half a command stays as it is. Escape clears it, and then the way is free.
    terminal.type_text("half");
    terminal.follow(&one);
    assert!(terminal.state().is_typing && terminal.state().here == three);
    terminal.type_text("\u{1b}");
    until(&terminal, |terminal| {
        waits(terminal) && text(terminal).matches(&format!("PS {}>", one.display())).count() > 1
    });
    assert!(!text(&terminal).contains("half Set-Location"));

    terminal.type_text("exit\r");
    while let Some(news) = running.next_blocking() {
        if news == News::Ended {
            return;
        }
        text(&terminal);
    }
    panic!("it never ended");
}

#[test]
fn dropping_the_job_ends_powershell() {
    let folder = Folder::new("drop");
    let (terminal, running) = open(&folder.0, (80, 25), History::NotKept).unwrap();
    until(&terminal, waits);
    terminal.type_text("ping -t 127.0.0.1\r");
    until(&terminal, |terminal| {
        // The window takes the news too. The terminal waits when nobody does.
        while running.is_waiting() {
            running.next_blocking();
        }
        text(terminal).contains("127.0.0.1:")
    });
    // Its output goes on, so only the end of everything keeps the last state.
    let shared = Arc::downgrade(&terminal.shared);
    drop((terminal, running));
    let start = Instant::now();
    while shared.upgrade().is_some() {
        assert!(start.elapsed() < Duration::from_secs(60));
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_folder_that_is_gone_is_said() {
    let gone = std::env::temp_dir().join("terminal-that-is-not-there");
    let (_terminal, running) = open(&gone, (80, 25), History::NotKept).unwrap();
    assert_eq!((running.next_blocking(), running.next_blocking()), (Some(News::Failed("not_found")), None));
}

#[test]
fn pasted_text_brings_no_codes_along() {
    let (input, waiting) = mpsc::channel();
    let state = State {
        screen: Screen::new(80, 25),
        waits: true,
        is_typing: false,
        here: PathBuf::new(),
        wanted: PathBuf::new(),
    };
    let shared = Arc::new(Shared { state: Mutex::new(state), is_told: AtomicBool::new(false) });
    let terminal = Terminal { shared, input };
    let sent = || match waiting.try_recv() {
        Ok(Input::Text(text)) => Some(String::from_utf8(text).unwrap()),
        _ => None,
    };
    terminal.paste("a\r\nb\u{1b}[201~\nc\t\u{7}d");
    assert_eq!(sent().unwrap(), "a\rb[201~\rc\td");
    terminal.state().screen.marks_paste = true;
    terminal.paste("a\nb");
    assert_eq!(sent().unwrap(), "\u{1b}[200~a\rb\u{1b}[201~");
    terminal.paste("\u{1b}");
    assert_eq!(sent(), None);
}
