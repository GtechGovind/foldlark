//! The Linux systems that Windows runs on this PC.
//!
//! Windows shows their files below `\\wsl.localhost`. Looking there starts the system, so nothing here does that
//! before the user goes there.

use std::{
    io,
    os::windows::process::CommandExt,
    path::{Component, Path, PathBuf, Prefix},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use backend_core::navigation::from_name;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::{
    shell::{registry::Key, system_folder},
    signal::{Signal, wait_any},
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
const SERVER: &str = "wsl.localhost";
/// The same place before Windows 11.
const OLD_SERVER: &str = "wsl$";
/// While a system is made or taken away, its state is another one.
const INSTALLED: u32 = 1;
/// A system that was asleep starts first.
const LIMIT: Duration = Duration::from_secs(20);

/// Who may do what with a file, as Linux has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permissions {
    /// The last nine bits are for the owner, the group and everybody else.
    pub mode: u32,
    pub owner: Option<String>,
    pub group: Option<String>,
}

/// Their names, sorted. Only reads what Windows has noted.
pub fn linux_systems() -> Vec<String> {
    systems_below(&Key::of_user(), KEY)
}

/// Calls `on_change` with the systems now, and again after each change, until `stop` is set.
pub fn watch_linux_systems(stop: &Signal, on_change: &mut dyn FnMut(Vec<String>)) {
    // Without the key there has never been one. The first one is then seen at the next start.
    let key = Key::of_user().open(KEY).ok().flatten();
    loop {
        // Asked before the look, so that no change is missed.
        let changed = key.as_ref().and_then(|key| {
            let changed = Signal::new().ok()?;
            key.tell_changes(&changed).ok()?;
            Some(changed)
        });
        on_change(linux_systems());
        let handles: Vec<_> = [Some(stop), changed.as_ref()].into_iter().flatten().map(Signal::handle).collect();
        if wait_any(&handles, None) != Some(1) {
            return;
        }
    }
}

fn systems_below(user: &Key, path: &str) -> Vec<String> {
    let Ok(Some(key)) = user.open(path) else { return Vec::new() };
    let installed =
        |id: &String| key.read(id, "State").ok().flatten().and_then(|state| state.number()) == Some(INSTALLED);
    let name = |id: String| key.read(&id, "DistributionName").ok()??.as_text();
    let mut names: Vec<String> = key.names().into_iter().filter(installed).filter_map(name).collect();
    // The name becomes a part of a path and of a command.
    names.retain(|name| !name.is_empty() && !name.starts_with('-') && !name.contains(['\\', '/', '"']));
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// Where the files of a system are.
pub fn linux_root(system: &str) -> PathBuf {
    PathBuf::from(format!(r"\\{SERVER}\{system}\"))
}

/// Where Windows shows a path such as `/home` of the system that is used by default.
pub fn default_linux_folder(path: &str) -> Option<PathBuf> {
    let id = Key::of_user().read(KEY, "DefaultDistribution").ok()??.as_text()?;
    let name = Key::of_user().read(&format!(r"{KEY}\{id}"), "DistributionName").ok()??.as_text()?;
    // Only a system that is ready, and whose name can be a part of a path.
    linux_systems().contains(&name).then(|| folder_in(&name, path))
}

fn folder_in(system: &str, path: &str) -> PathBuf {
    linux_root(system).join(path.trim_start_matches('/').replace('/', r"\"))
}

/// The system that a path belongs to, and the path inside as Linux knows it. `None` for all other paths.
pub fn linux_path(path: &Path) -> Option<(String, String)> {
    let mut parts = path.components();
    let Component::Prefix(prefix) = parts.next()? else { return None };
    let (Prefix::UNC(server, system) | Prefix::VerbatimUNC(server, system)) = prefix.kind() else { return None };
    if !server.eq_ignore_ascii_case(SERVER) && !server.eq_ignore_ascii_case(OLD_SERVER) {
        return None;
    }
    let mut inside = String::new();
    for part in parts {
        if let Component::Normal(name) = part {
            inside.push('/');
            inside.push_str(&String::from_utf8(from_name(name.to_str()?)).ok()?);
        }
    }
    let inside = if inside.is_empty() { "/".into() } else { inside };
    Some((system.to_str()?.to_owned(), inside))
}

/// Windows' own program for Linux, by its full path.
pub fn wsl() -> PathBuf {
    system_folder().join("wsl.exe")
}

/// Asks the Linux system about one of its files. `None` when `path` is somewhere else.
pub fn linux_permissions(path: &Path) -> io::Result<Option<Permissions>> {
    let Some((system, inside)) = linux_path(path) else { return Ok(None) };
    // No shell reads this, so a name can never become a command. It starts with a slash, so it is no option either.
    let mut child = Command::new(wsl())
        .args(["--distribution", &system, "--exec", "stat", "-c", "%a %U %G", &inside])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()?;
    let started = Instant::now();
    while child.try_wait()?.is_none() {
        if started.elapsed() > LIMIT {
            child.kill()?;
            return Err(io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let answer = child.wait_with_output()?;
    let text = String::from_utf8_lossy(&answer.stdout);
    read_answer(&text).map(Some).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// Such as "644 anna users". A user that has no name any more is "UNKNOWN".
fn read_answer(text: &str) -> Option<Permissions> {
    let mut words = text.split_whitespace();
    let mode = u32::from_str_radix(words.next()?, 8).ok()?;
    let mut name = || words.next().filter(|name| *name != "UNKNOWN").map(str::to_owned);
    Some(Permissions { mode, owner: name(), group: name() })
}

#[cfg(test)]
#[path = "../../tests/unit/drives/linux.rs"]
mod tests;
