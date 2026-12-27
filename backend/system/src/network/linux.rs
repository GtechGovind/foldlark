//! The systems of the Windows Subsystem for Linux. Reads only what Windows noted about them, so none is started.

use std::path::PathBuf;

use crate::shell::registry::Key;

const PLACE: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";

/// The names of all installed systems.
pub fn linux_systems() -> Vec<String> {
    // Without any, the key is not there.
    let ids = Key::of_user().names(PLACE).unwrap_or_default();
    ids.iter().filter_map(|id| name(id)).collect()
}

/// Where Windows shows a path such as `/home` of the system that is used by default.
pub fn linux_path(path: &str) -> Option<PathBuf> {
    let id = Key::of_user().read(PLACE, "DefaultDistribution").ok()??.as_text()?;
    Some(path_in(&name(&id)?, path))
}

fn path_in(system: &str, path: &str) -> PathBuf {
    format!(r"\\wsl.localhost\{system}\{}", path.trim_start_matches('/').replace('/', r"\")).into()
}

fn name(id: &str) -> Option<String> {
    let name = Key::of_user().read(&format!(r"{PLACE}\{id}"), "DistributionName").ok()??.as_text()?;
    // It becomes a part of a path.
    (!name.is_empty() && !name.contains(['\\', '/'])).then_some(name)
}

#[cfg(test)]
#[path = "../../tests/unit/network/linux.rs"]
mod tests;
