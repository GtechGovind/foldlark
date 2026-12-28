//! Real Open and Save windows, on a desktop that nobody sees.
//!
//! The program starts itself again there, and once more for each window. Those run with a registry of their own in
//! a temporary folder, so the settings of the user stay as they are.
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "windows/program.rs"]
mod program;

use std::{
    fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use plugin_api::{
    Plugin, PluginError,
    dialogs::{DialogNews, DialogQuestion, DialogWords},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM},
        System::{
            StationsAndDesktops::{
                CloseDesktop, CreateDesktopW, DESKTOP_CREATEWINDOW, DESKTOP_ENUMERATE, DESKTOP_HOOKCONTROL,
                DESKTOP_READOBJECTS, DESKTOP_WRITEOBJECTS,
            },
            Threading::{
                CreateProcessW, GetExitCodeProcess, INFINITE, PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN},
            WindowsAndMessaging::{
                BM_CLICK, FindWindowExW, FindWindowW, GetWindowRect, IsWindowVisible, PostMessageW, WM_CLOSE,
                WM_KEYDOWN, WM_KEYUP,
            },
        },
    },
    core::{PWSTR, w},
};

const LIMIT: Duration = Duration::from_secs(20);
/// The plugin has the list of folders for the window that is open.
static HAS_FOLDERS: AtomicBool = AtomicBool::new(false);

fn main() {
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        Some("window") => program::show(&arguments.collect::<Vec<_>>()),
        Some("unseen") => unseen(),
        // What `cargo test` may ask of every test program.
        Some("--list") => {}
        _ => std::process::exit(on_a_new_desktop()),
    }
}

/// Runs this program again where its windows are in front of nobody.
fn on_a_new_desktop() -> i32 {
    let name = format!("undofold-test-{}", std::process::id());
    let mut wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut line: Vec<u16> =
        format!("\"{}\" unseen", std::env::current_exe().unwrap().display()).encode_utf16().chain([0]).collect();
    // SAFETY: all texts end with a zero and outlive the calls, the other pointers are to locals, and each handle
    // is closed once.
    unsafe {
        let rights =
            [DESKTOP_CREATEWINDOW, DESKTOP_ENUMERATE, DESKTOP_HOOKCONTROL, DESKTOP_READOBJECTS, DESKTOP_WRITEOBJECTS];
        let rights = rights.iter().fold(0, |all, right| all | right.0);
        let desktop =
            CreateDesktopW(windows::core::PCWSTR(wide.as_ptr()), None, None, Default::default(), rights, None).unwrap();
        let how = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(wide.as_mut_ptr()),
            ..Default::default()
        };
        let mut started = PROCESS_INFORMATION::default();
        CreateProcessW(
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            Default::default(),
            None,
            None,
            &raw const how,
            &raw mut started,
        )
        .unwrap();
        WaitForSingleObject(started.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(started.hProcess, &raw mut code).unwrap();
        CloseHandle(started.hThread).unwrap();
        CloseHandle(started.hProcess).unwrap();
        CloseDesktop(desktop).unwrap();
        code as i32
    }
}

type Check = fn(&Place);

fn unseen() {
    let place = Place::new();
    let tests: [(&str, Check); 4] = [
        ("an open window shows the chosen folder", open_window),
        ("a save window keeps the name of the file", save_window),
        ("a window that chooses a folder shows it and chooses nothing", folder_window),
        ("nothing stays after a stop", stop),
    ];
    for (name, test) in tests {
        println!("{name}");
        test(&place);
    }
    println!("{} tests ok", tests.len());
}

struct Place(PathBuf);

impl Place {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("undofold-dialogs-{}", std::process::id()));
        for name in ["start", "first", "R&D and more"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        Self(fs::canonicalize(&root).unwrap().to_str().unwrap().trim_start_matches(r"\\?\").into())
    }

    fn folders(&self) -> Vec<PathBuf> {
        vec![self.0.join("first"), self.0.join("R&D and more")]
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // The registry of the last window may still be in use for a moment.
        for _ in 0..50 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// The plugin, as the app uses it.
struct Helper {
    stop: Arc<AtomicBool>,
    work: Option<JoinHandle<Result<(), PluginError>>>,
}

impl Helper {
    fn start(place: &Place) -> Self {
        HAS_FOLDERS.store(false, Ordering::Relaxed);
        let program = env!("CARGO_BIN_EXE_undofold-dialog-helper").into();
        let plugin = Arc::new(Plugin::at(program, vec![place.0.clone().into()]));
        let (stop, folders) = (Arc::new(AtomicBool::new(false)), place.folders());
        let stopped = stop.clone();
        let work = thread::spawn(move || {
            let words = DialogWords { button: "Recent folders (Ctrl+G)".into(), empty: "Nothing yet".into() };
            plugin.call(
                &DialogQuestion::Watch(words),
                Duration::from_secs(60),
                &|| stopped.load(Ordering::Relaxed),
                &mut |news: DialogNews| {
                    if news == DialogNews::Opened {
                        let (plugin, question) = (plugin.clone(), DialogQuestion::Folders(folders.clone()));
                        thread::spawn(move || {
                            plugin.call::<_, ()>(&question, LIMIT, &|| false, &mut |_: ()| ()).unwrap();
                            HAS_FOLDERS.store(true, Ordering::Relaxed);
                        });
                    }
                },
            )
        });
        // Windows names the window in front only on the desktop of the user. So here it has to hear of each new one.
        // SAFETY: a plain question.
        until("the helper listens", || unsafe { FindWindowW(w!("UndofoldDialogHelper"), None).ok() });
        Self { stop, work: Some(work) }
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(work) = self.work.take() {
            assert_eq!(work.join().unwrap(), Err(PluginError::Stopped));
        }
    }
}

/// An Open or Save window of a program that knows nothing of us.
struct Other {
    program: Child,
    said: Receiver<String>,
    window: HWND,
}

impl Other {
    fn open(kind: &str, place: &Place) -> Self {
        let mut program = Command::new(std::env::current_exe().unwrap())
            .args(["window", kind])
            .arg(&place.0)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(program.stdout.take().unwrap()).lines();
        let (sender, said) = channel();
        thread::spawn(move || lines.map_while(Result::ok).all(|line| sender.send(line).is_ok()));
        let mut other = Self { program, said, window: HWND::default() };
        let number: isize = other.hear("window ").parse().unwrap();
        other.window = HWND(number as *mut _);
        other
    }

    /// Waits for a line that begins like this, and gives the rest.
    fn hear(&self, begin: &str) -> String {
        let limit = Instant::now() + LIMIT;
        loop {
            let left = limit.saturating_duration_since(Instant::now());
            let line = self.said.recv_timeout(left).unwrap_or_else(|_| panic!("nothing about {begin}"));
            if let Some(rest) = line.strip_prefix(begin) {
                return rest.into();
            }
        }
    }

    fn close(mut self) {
        post(self.window, WM_CLOSE, 0);
        self.program.wait().unwrap();
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        // An error means it has ended.
        let _ = self.program.kill();
    }
}

fn post(to: HWND, message: u32, value: usize) {
    // SAFETY: only numbers.
    unsafe { PostMessageW(Some(to), message, WPARAM(value), LPARAM(0)).unwrap() };
}

fn until<T>(what: &str, find: impl Fn() -> Option<T>) -> T {
    let limit = Instant::now() + LIMIT;
    loop {
        if let Some(found) = find() {
            return found;
        }
        assert!(Instant::now() < limit, "{what}");
        thread::sleep(Duration::from_millis(20));
    }
}

/// The window with our button, while it shows.
fn bar() -> Option<HWND> {
    // SAFETY: plain questions about windows.
    unsafe {
        let bar = FindWindowW(w!("UndofoldDialogHelper"), None).ok()?;
        IsWindowVisible(bar).as_bool().then_some(bar)
    }
}

fn area(window: HWND) -> RECT {
    let mut area = RECT::default();
    // SAFETY: `area` is a local.
    unsafe { GetWindowRect(window, &raw mut area).unwrap() };
    area
}

/// Presses the button and chooses the line with this number, counted from 1.
fn choose(line: usize) {
    let bar = until("the button", bar);
    // SAFETY: a plain question.
    let button = unsafe { FindWindowExW(Some(bar), None, w!("BUTTON"), None).unwrap() };
    until("the list of folders", || HAS_FOLDERS.load(Ordering::Relaxed).then_some(()));
    post(button, BM_CLICK, 0);
    // SAFETY: as above.
    until("the menu", || unsafe { FindWindowW(w!("#32768"), None).ok() });
    for key in std::iter::repeat_n(VK_DOWN, line).chain([VK_RETURN]) {
        post(bar, WM_KEYDOWN, key.0.into());
        post(bar, WM_KEYUP, key.0.into());
    }
}

fn open_window(place: &Place) {
    let mut helper = Helper::start(place);
    let other = Other::open("open", place);
    assert_eq!(other.hear("folder "), place.0.join("start").to_str().unwrap());
    let (bar, window) = (area(until("the button", bar)), area(other.window));
    assert!(bar.top >= window.top && bar.left >= window.left - 1, "{bar:?} {window:?}");
    assert!(bar.right - bar.left > 60 && bar.bottom - bar.top > 15, "{bar:?}");

    choose(2);
    assert_eq!(other.hear("folder "), place.0.join("R&D and more").to_str().unwrap());
    choose(1);
    assert_eq!(other.hear("folder "), place.0.join("first").to_str().unwrap());

    // Gone meanwhile: nothing happens, not even an error of the window.
    fs::remove_dir(place.0.join("R&D and more")).unwrap();
    choose(2);
    thread::sleep(Duration::from_millis(500));
    assert!(other.said.try_iter().all(|line| !line.starts_with("folder ")));
    fs::create_dir(place.0.join("R&D and more")).unwrap();

    other.close();
    until("the button goes with the window", || self::bar().is_none().then_some(()));
    helper.stop();
}

fn save_window(place: &Place) {
    let mut helper = Helper::start(place);
    let other = Other::open("save", place);
    assert_eq!(other.hear("name "), "my letter.txt");
    assert_eq!(other.hear("folder "), place.0.join("start").to_str().unwrap());
    choose(1);
    assert_eq!(other.hear("folder "), place.0.join("first").to_str().unwrap());
    // It still waits for the user, with the same name, and nothing was saved.
    thread::sleep(Duration::from_millis(500));
    // Windows may hide the ending, as in all windows of this user.
    let name = program::field_text(other.window).unwrap();
    assert!(["my letter", "my letter.txt"].contains(&name.as_str()), "{name}");
    assert!(other.said.try_iter().all(|line| !line.starts_with("chosen ")));
    assert!(place.folders().iter().all(|folder| fs::read_dir(folder).unwrap().next().is_none()));
    // SAFETY: a plain question.
    assert!(unsafe { IsWindowVisible(other.window).as_bool() });
    other.close();
    helper.stop();
}

fn folder_window(place: &Place) {
    let mut helper = Helper::start(place);
    let other = Other::open("folder", place);
    other.hear("folder ");
    choose(2);
    assert_eq!(other.hear("folder "), place.0.join("R&D and more").to_str().unwrap());
    thread::sleep(Duration::from_millis(500));
    assert!(other.said.try_iter().all(|line| !line.starts_with("chosen ")));
    other.close();
    helper.stop();
}

fn stop(place: &Place) {
    let mut helper = Helper::start(place);
    let other = Other::open("open", place);
    until("the button", bar);
    helper.stop();
    until("the button is gone", || bar().is_none().then_some(()));
    other.close();
}
