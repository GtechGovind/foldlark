//! What programs wrote into the registry as plain commands, such as "Open Git Bash here".

use std::path::Path;

use backend_system::shell::registry::Key;
use plugin_api::shell::{Choice, Entry, Target};
use windows::{
    Win32::UI::{
        Shell::{SEE_MASK_CLASSKEY, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
    core::{GUID, HSTRING, PCWSTR},
};

use crate::{
    add_ons::parse,
    classic::Kind,
    entries::clean,
    pictures::{full_text, icon_at},
};

/// The app has these itself.
const OURS: [&str; 17] = [
    "cmd",
    "edit",
    "explore",
    "find",
    "new",
    "open",
    "openas",
    "opennew",
    "pintohome",
    "pintohomefile",
    "play",
    "powershell",
    "print",
    "printto",
    "properties",
    "runas",
    "setdesktopwallpaper",
];
/// Windows hides an entry with one of these, or asks something that only File Explorer can answer.
const HIDDEN: [&str; 9] = [
    "AppliesTo",
    "AttributeMask",
    "CommandStateHandler",
    "Extended",
    "HideBasedOnVelocityId",
    "LegacyDisable",
    "OnlyInBrowserWindow",
    "ProgrammaticAccessOnly",
    "ShowBasedOnVelocityId",
];
/// Windows starts the program once for each file, and stops offering it for more files than this.
const MOST_FILES: usize = 15;
const MOST_ENTRIES: usize = 50;
const MOST_LEVELS: usize = 3;

pub struct Verb {
    pub label: String,
    /// The command is a class instead of a program.
    pub handler: Option<GUID>,
    /// Where its icon is.
    icon: Option<String>,
    below: Vec<Verb>,
    choice: Choice,
}

impl Verb {
    /// Loads the icons, which may read other files.
    pub fn entry(&self) -> Entry {
        Entry {
            label: self.label.clone(),
            icon: self.icon.as_deref().and_then(icon_at),
            is_blocked: false,
            is_checked: false,
            starts_group: false,
            below: self.below.iter().map(Self::entry).collect(),
            choice: self.choice.clone(),
        }
    }
}

/// The commands for one kind and `count` files, by their name in the registry.
pub fn of_kind(kind: &str, count: usize) -> Vec<(String, Verb)> {
    below(&Key::of_classes(), kind, count, MOST_LEVELS)
}

fn below(classes: &Key, key: &str, count: usize, levels: usize) -> Vec<(String, Verb)> {
    let Ok(Some(shell)) = classes.open(&format!(r"{key}\shell")) else { return Vec::new() };
    let names = shell.names().into_iter().take(MOST_ENTRIES).map(|name| (name.to_lowercase(), name));
    let others = names.filter(|(lower, _)| !OURS.contains(&lower.as_str()));
    others.filter_map(|(lower, name)| Some((lower, read(classes, &shell, key, &name, count, levels)?))).collect()
}

fn read(classes: &Key, shell: &Key, key: &str, name: &str, count: usize, levels: usize) -> Option<Verb> {
    let has = |value: &str| shell.read(name, value).is_ok_and(|value| value.is_some());
    let fits = match shell.text(name, "MultiSelectModel").unwrap_or_default().to_lowercase().as_str() {
        "single" => count <= 1,
        "player" => true,
        _ => count <= MOST_FILES,
    };
    if !fits || HIDDEN.into_iter().any(has) {
        return None;
    }
    let label = shell.text(name, "MUIVerb").or_else(|| shell.text(name, "")).filter(|label| !label.trim().is_empty());
    let label = clean(&full_text(label.as_deref().unwrap_or(name)))?;
    let handler = shell.text(name, "ExplorerCommandHandler").as_deref().and_then(parse);
    let deeper = if has("SubCommands") {
        // Names of commands in a list for all programs are not supported. Few use it.
        shell.text(name, "SubCommands").filter(String::is_empty).map(|_| format!(r"{key}\shell\{name}"))
    } else {
        shell.text(name, "ExtendedSubCommandsKey")
    };
    let inside: Vec<_> = match deeper {
        Some(_) if levels == 1 => return None,
        Some(deeper) => below(classes, &deeper, count, levels - 1).into_iter().map(|(_, verb)| verb).collect(),
        None => Vec::new(),
    };
    let starts = |way: &str| shell.open(&format!(r"{name}\{way}")).is_ok_and(|key| key.is_some());
    if inside.is_empty() && handler.is_none() && !starts("command") && !starts("DropTarget") {
        return None;
    }
    let choice = Choice::Verb { key: key.into(), verb: name.into() };
    Some(Verb { label, handler, icon: shell.text(name, "Icon"), below: inside, choice })
}

/// Starts the command for each file, or for the folder itself.
pub fn run(key: &str, verb: &str, target: &Target) -> Result<(), &'static str> {
    let items = if target.items.is_empty() { std::slice::from_ref(&target.folder) } else { &target.items[..] };
    items.iter().take(MOST_FILES).try_for_each(|item| start(key, verb, item, &target.folder))
}

fn start(key: &str, verb: &str, item: &Path, folder: &Path) -> Result<(), &'static str> {
    item.symlink_metadata().map_err(|_| "not_found")?;
    let kind = Kind::open(key);
    if kind.0.is_invalid() {
        return Err("changed");
    }
    let file = HSTRING::from(backend_system::operations::shell_path(item).map_err(|_| "not_found")?.as_path());
    let (verb, folder) = (HSTRING::from(verb), HSTRING::from(folder));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // The app tells the user what went wrong, so Windows need not.
        fMask: SEE_MASK_CLASSKEY | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hkeyClass: kind.0,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` has its size set, and the key and the texts it points to live through the call.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|error| crate::reason(&error))
}

#[cfg(test)]
#[path = "../tests/unit/verbs.rs"]
mod tests;
