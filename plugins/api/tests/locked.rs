//! A plugin that opens risky files must not be able to do anything else. This test starts itself again as one,
//! first free, to see that each trick works, and then locked down.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs::{self, File},
    io::Read,
    net::{TcpListener, TcpStream, UdpSocket},
    os::windows::io::{AsHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use plugin_api::{Lock, Plugin, PluginError, Reply, serve};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TOKEN_APPCONTAINER_INFORMATION, TOKEN_QUERY, TokenAppContainerSid},
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryW},
            Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
    core::{s, w},
};

const LONG: Duration = Duration::from_secs(20);
const MEMORY: usize = 256 << 20;

fn main() {
    if std::env::args().nth(2).as_deref() == Some("plugin") {
        return serve("test", answer).unwrap();
    }
    let checks: [(&str, fn()); 9] = [
        ("reaches nothing but what it is given", reaches_nothing),
        ("does not see who the user is", knows_nobody),
        ("memory has an end", memory_ends),
        ("bad files never use up its starts", starts_again),
        ("a handed over file is only for reading", only_reads),
        ("one that needs no windows gets none", has_no_windows),
        ("two with different names cannot meet", never_meet),
        ("an endless answer has an end", endless_ends),
        ("rubbish is no answer", rubbish_ends),
    ];
    for (name, check) in checks {
        check();
        println!("{name} ... ok");
    }
}

/// What a bad file could try. 1 means that it worked.
fn answer(question: (String, String), _: &Reply) -> Result<u64, &'static str> {
    let (what, with) = question;
    let worked = |worked: bool| Ok(u64::from(worked));
    match what.as_str() {
        "read" => worked(fs::read(with).is_ok()),
        "list" => worked(fs::read_dir(with).is_ok()),
        "write" => worked(fs::write(with, "x").is_ok()),
        "connect" => worked(TcpStream::connect_timeout(&with.parse().unwrap(), Duration::from_secs(2)).is_ok()),
        "send" => worked(UdpSocket::bind("0.0.0.0:0").and_then(|socket| socket.send_to(b"x", with)).is_ok()),
        "start" => worked(Command::new(with).args(["/c", "exit"]).status().is_ok()),
        "names" => {
            let secret = with.to_lowercase();
            worked(std::env::vars().any(|(_, value)| value.to_lowercase().contains(&secret)))
        }
        "file" => {
            let mut text = String::new();
            taken(&with).read_to_string(&mut text).map_err(|_| "unreadable")?;
            Ok(text.len() as u64)
        }
        "change" => {
            use std::io::Write;
            worked(taken(&with).write_all(b"changed").is_ok())
        }
        "memory" => {
            let mut all = Vec::new();
            loop {
                all.push(vec![1_u8; 1 << 20]);
            }
        }
        "crash" => std::process::abort(),
        "window" => worked(touches_the_screen()),
        "who" => Ok(own_container()),
        "own number" => Ok(std::process::id().into()),
        "see" => {
            let id = with.parse().map_err(|_| "unknown")?;
            // SAFETY: the new handle is closed once.
            let found = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) };
            // SAFETY: as above.
            worked(found.map(|found| unsafe { CloseHandle(found) }).is_ok())
        }
        "loop" => loop {
            std::hint::black_box(());
        },
        "rubbish" => {
            use std::io::Write;
            let bytes: &[u8] = match with.as_str() {
                "text" => b"\x04\0\0\0oops",
                // It says that 4 GB follow.
                "size" => b"\xff\xff\xff\xffoops",
                _ => &[0; 64],
            };
            let _ = std::io::stdout().write_all(bytes);
            let _ = std::io::stdout().flush();
            std::thread::sleep(LONG);
            Ok(1)
        }
        "deep" => {
            use std::io::Write;
            let body = "[".repeat(1_000_000);
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(&(body.len() as u32).to_le_bytes());
            let _ = out.write_all(body.as_bytes());
            let _ = out.flush();
            std::thread::sleep(LONG);
            Ok(1)
        }
        _ => Err("unknown"),
    }
}

/// Asks for the screen as every program with a window does.
fn touches_the_screen() -> bool {
    type GetScreen = unsafe extern "system" fn(*const std::ffi::c_void) -> *const std::ffi::c_void;
    // SAFETY: both names end with a zero, and `GetDC` has this type.
    unsafe {
        let Ok(library) = LoadLibraryW(w!("user32.dll")) else { return false };
        let Some(get) = GetProcAddress(library, s!("GetDC")) else { return false };
        !std::mem::transmute::<unsafe extern "system" fn() -> isize, GetScreen>(get)(std::ptr::null()).is_null()
    }
}

/// A number made of the name of the AppContainer. 0 outside of one.
fn own_container() -> u64 {
    let mut token = HANDLE::default();
    let mut found = [0_u64; 32];
    let mut size = 0;
    // SAFETY: the pointers are to locals with the sizes we say, and the id is inside `found`.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).unwrap();
        let room = size_of_val(&found) as u32;
        GetTokenInformation(token, TokenAppContainerSid, Some(found.as_mut_ptr().cast()), room, &mut size).unwrap();
        CloseHandle(token).unwrap();
        if (*found.as_ptr().cast::<TOKEN_APPCONTAINER_INFORMATION>()).TokenAppContainer.is_invalid() {
            return 0;
        }
    }
    let id = size_of::<TOKEN_APPCONTAINER_INFORMATION>() / 8;
    found[id..].iter().fold(1, |sum: u64, part| sum.wrapping_mul(31).wrapping_add(*part))
}

fn taken(handle: &str) -> File {
    // SAFETY: the app has just opened it for this program alone.
    unsafe { OwnedHandle::from_raw_handle(handle.parse::<u64>().unwrap() as _) }.into()
}

fn free() -> Plugin {
    // The first argument is the folder for logs. This one is a file, so there are none.
    let program = std::env::current_exe().unwrap();
    Plugin::at(program.clone(), vec![program.into(), "plugin".into()])
}

fn locked() -> Plugin {
    named("Foldlark.Test", true)
}

fn named(name: &str, draws: bool) -> Plugin {
    free().locked(Lock { name: name.into(), memory: MEMORY, draws })
}

fn ask(plugin: &Plugin, what: &str, with: &str) -> Result<u64, PluginError> {
    plugin.call(&(what, with), LONG, &|| false, &mut |_: u32| ())
}

fn hand_over(plugin: &Plugin, what: &str, file: &File) -> Result<u64, PluginError> {
    let question = |given: &[u64]| (what.to_owned(), given[0].to_string());
    plugin.call_with(&[file.as_handle()], &question, LONG, &|| false, &mut |_: u32| ())
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("locked-test-{}-{name}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn reaches_nothing() {
    let folder = Folder::new("reach");
    let secret = folder.0.join("secret.txt");
    fs::write(&secret, "secret").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let command = format!("{}\\System32\\cmd.exe", std::env::var("SystemRoot").unwrap());
    let home = std::env::var("USERPROFILE").unwrap();
    let tricks = [
        ("read", text(&secret)),
        ("list", text(&folder.0)),
        ("list", &home),
        ("write", text(&folder.0.join("new.txt"))),
        ("connect", &address),
        ("start", &command),
    ]
    .map(|(what, with)| (what, with.to_owned()));
    let (free, locked, stricter) = (free(), locked(), named("Foldlark.Test", false));
    for (what, with) in &tricks {
        assert_eq!(ask(&free, what, with), Ok(1), "{what} does not even work without a lock");
        let _ = fs::remove_file(folder.0.join("new.txt"));
        for locked in [&locked, &stricter] {
            assert_eq!(ask(locked, what, with), Ok(0), "{what} {with}");
        }
    }
    assert!(!folder.0.join("new.txt").exists());

    // Windows throws these away without a word, so only the other end can tell.
    let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
    receiver.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    let address = receiver.local_addr().unwrap().to_string();
    for (plugin, arrives) in [(&free, true), (&locked, false), (&stricter, false)] {
        ask(plugin, "send", &address).unwrap();
        assert_eq!(receiver.recv(&mut [0; 8]).is_ok(), arrives);
    }
    // The one file that it is given works all the same.
    for locked in [&locked, &stricter] {
        assert_eq!(hand_over(locked, "file", &File::open(&secret).unwrap()), Ok(6));
    }
}

fn knows_nobody() {
    let user = std::env::var("USERNAME").unwrap();
    assert_eq!(ask(&free(), "names", &user), Ok(1));
    assert_eq!(ask(&locked(), "names", &user), Ok(0));
}

fn memory_ends() {
    let plugin = locked();
    assert_eq!(ask(&plugin, "memory", ""), Err(PluginError::Failed("too_much_memory".into())));
    assert_eq!(ask(&plugin, "read", "nothing"), Ok(0));
}

fn starts_again() {
    let plugin = locked();
    for _ in 0..6 {
        assert_eq!(ask(&plugin, "crash", ""), Err(PluginError::Broken));
    }
    assert_eq!(ask(&plugin, "read", "nothing"), Ok(0));
}

fn only_reads() {
    let folder = Folder::new("only");
    let path = folder.0.join("a.txt");
    fs::write(&path, "as it was").unwrap();
    let plugin = locked();
    assert_eq!(hand_over(&plugin, "change", &File::open(&path).unwrap()), Ok(0));
    assert_eq!(fs::read_to_string(&path).unwrap(), "as it was");
}

fn has_no_windows() {
    assert_eq!(ask(&named("Foldlark.Test", true), "window", ""), Ok(1), "the trick does not even work");
    let without = named("Foldlark.Test", false);
    assert!(ask(&without, "window", "") != Ok(1));
    assert_eq!(ask(&without, "read", "nothing"), Ok(0));
}

fn never_meet() {
    let (one, other, same) = (named("Foldlark.One", false), named("Foldlark.Two", false), named("Foldlark.One", false));
    let who = |plugin| ask(plugin, "who", "").unwrap();
    assert_eq!(ask(&free(), "who", ""), Ok(0));
    assert_eq!(who(&one), who(&same));
    assert_ne!(who(&one), who(&other));
    let number = ask(&one, "own number", "").unwrap().to_string();
    assert_eq!(ask(&free(), "see", &number), Ok(1), "the trick does not even work");
    assert_eq!(ask(&other, "see", &number), Ok(0));
    let app = std::process::id().to_string();
    assert_eq!(ask(&other, "see", &app), Ok(0));
}

fn endless_ends() {
    let plugin = named("Foldlark.Test", false);
    let short = Duration::from_millis(300);
    let begun = std::time::Instant::now();
    let answer: Result<u64, _> = plugin.call(&("loop", ""), short, &|| false, &mut |_: u32| ());
    assert_eq!(answer, Err(PluginError::TooSlow));
    assert!(begun.elapsed() < Duration::from_secs(10));
    assert!(!plugin.is_running());
    assert_eq!(ask(&plugin, "read", "nothing"), Ok(0));
}

fn rubbish_ends() {
    let plugin = named("Foldlark.Test", false);
    for (what, with) in [("rubbish", "text"), ("rubbish", "size"), ("rubbish", "zeros"), ("deep", "")] {
        assert_eq!(ask(&plugin, what, with), Err(PluginError::Broken), "{what} {with}");
    }
    assert_eq!(ask(&plugin, "read", "nothing"), Ok(0));
}
