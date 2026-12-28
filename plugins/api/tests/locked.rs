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

use plugin_api::{Plugin, PluginError, Reply, serve};

const LONG: Duration = Duration::from_secs(20);
const MEMORY: usize = 256 << 20;

fn main() {
    if std::env::args().nth(2).as_deref() == Some("plugin") {
        return serve("test", answer).unwrap();
    }
    let checks: [(&str, fn()); 5] = [
        ("reaches nothing but what it is given", reaches_nothing),
        ("does not see who the user is", knows_nobody),
        ("memory has an end", memory_ends),
        ("bad files never use up its starts", starts_again),
        ("a handed over file is only for reading", only_reads),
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
        _ => Err("unknown"),
    }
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
    free().locked(MEMORY)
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
    let (free, locked) = (free(), locked());
    for (what, with) in &tricks {
        assert_eq!(ask(&free, what, with), Ok(1), "{what} does not even work without a lock");
        let _ = fs::remove_file(folder.0.join("new.txt"));
        assert_eq!(ask(&locked, what, with), Ok(0), "{what} {with}");
    }
    assert!(!folder.0.join("new.txt").exists());

    // Windows throws these away without a word, so only the other end can tell.
    let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
    receiver.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    let address = receiver.local_addr().unwrap().to_string();
    for (plugin, arrives) in [(&free, true), (&locked, false)] {
        ask(plugin, "send", &address).unwrap();
        assert_eq!(receiver.recv(&mut [0; 8]).is_ok(), arrives);
    }
    // The one file that it is given works all the same.
    assert_eq!(hand_over(&locked, "file", &File::open(&secret).unwrap()), Ok(6));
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
