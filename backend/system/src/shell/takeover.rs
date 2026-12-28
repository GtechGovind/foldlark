//! Opens folders and drives with our app instead of File Explorer, for this user only, and gives them back.
//!
//! Windows looks for a verb in `Directory` or `Drive` first and in `Folder` after that. We write only to
//! the first two and to Win+E. The Control Panel, phones, libraries, zip files and the network are plain
//! `Folder`s, so they stay with File Explorer, and a place we pass on can never come back.
//!
//! What was there before is kept in the registry as well, in the same shape. So the script in `installer`
//! can put it back when the app is gone.

use std::path::Path;

use windows::{
    Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
    core::Result,
};

use super::registry::{Key, Value};

const CLASSES: &str = r"Software\Classes";
/// A copy of the values we replaced. A key is here only when it existed before.
const BEFORE: &str = r"Software\Foldlark\Before";
const OWN: &str = r"Software\Foldlark";
/// The part of Windows behind Win+E.
const WIN_E: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command";

/// Who opens folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takeover {
    /// File Explorer, or another program that is not ours.
    Off,
    /// Our app.
    On,
    /// Only a part is ours, our program file is gone, or another program took folders over after us.
    /// Taking over again or giving back repairs it.
    Broken,
}

/// One way to open a folder: values that only make sense together. The first one starts our program.
struct Way(Vec<(String, &'static str, Value)>);

impl Way {
    fn is_ours(&self, root: &Key) -> Result<bool> {
        self.0.first().map_or(Ok(false), |value| is_ours(root, value))
    }
}

/// Who opens folders now. `root` is the user's registry, or a test's own key.
pub fn state(root: &Key, program: &Path) -> Result<Takeover> {
    let ways = ways(program);
    let mut ours = 0;
    for way in &ways {
        ours += usize::from(way.is_ours(root)?);
    }
    if ours == 0 {
        // What was there before us is kept only until we give back.
        return Ok(if root.open(BEFORE)?.is_some() { Takeover::Broken } else { Takeover::Off });
    }
    let mut whole = ours == ways.len() && program.is_file();
    for value in ways.iter().flat_map(|way| &way.0) {
        whole = whole && is_ours(root, value)?;
    }
    Ok(if whole { Takeover::On } else { Takeover::Broken })
}

/// Lets `program` open folders. When a step fails, everything is put back.
pub fn take_over(root: &Key, program: &Path) -> Result<()> {
    let ways = ways(program);
    let taken = save(root, &ways).and_then(|()| {
        ways.iter()
            .flat_map(|way| &way.0)
            .try_for_each(|(key, name, value)| root.write(&format!(r"{CLASSES}\{key}"), name, Some(value)))
    });
    if taken.is_err() {
        // The first error is the one to report.
        let _ = give_back(root, program);
    }
    taken
}

/// Puts back what was there before. What another program changed after us stays as it is.
pub fn give_back(root: &Key, program: &Path) -> Result<()> {
    let ways = ways(program);
    for way in &ways {
        if !way.is_ours(root)? {
            continue;
        }
        // The value that starts our program goes last, so a stop halfway can be finished later.
        for value in way.0.iter().rev() {
            if is_ours(root, value)? {
                let (key, name, _) = value;
                let before = root.read(&format!(r"{BEFORE}\{key}"), name)?;
                root.write(&format!(r"{CLASSES}\{key}"), name, before.as_ref())?;
            }
        }
    }
    for key in keys(&ways) {
        if root.open(&format!(r"{BEFORE}\{key}"))?.is_none() {
            root.remove_empty(&format!(r"{CLASSES}\{key}"))?;
        }
    }
    root.remove_all(BEFORE)?;
    root.remove_empty(OWN)
}

/// Tells Windows, so that open windows and the desktop notice at once.
pub fn tell_windows() {
    // SAFETY: this event has no items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Keeps what we are about to replace. What is ours already was kept the first time.
fn save(root: &Key, ways: &[Way]) -> Result<()> {
    let first = root.open(BEFORE)?.is_none();
    for key in keys(ways) {
        if first && root.open(&format!(r"{CLASSES}\{key}"))?.is_some() {
            root.create(&format!(r"{BEFORE}\{key}"))?;
        }
    }
    // Also with nothing to keep, so that the next time does not count as the first.
    root.create(BEFORE)?;
    for way in ways {
        if way.is_ours(root)? {
            continue;
        }
        for (key, name, _) in &way.0 {
            let now = root.read(&format!(r"{CLASSES}\{key}"), name)?;
            root.write(&format!(r"{BEFORE}\{key}"), name, now.as_ref())?;
        }
    }
    Ok(())
}

fn is_ours(root: &Key, (key, name, value): &(String, &str, Value)) -> Result<bool> {
    Ok(root.read(&format!(r"{CLASSES}\{key}"), name)?.as_ref() == Some(value))
}

/// Everything we write, below `Software\Classes`.
fn ways(program: &Path) -> Vec<Way> {
    let program = program.display();
    let empty = || Value::text("");
    let folder = Value::text(&format!("\"{program}\" \"%1\""));
    let mut ways = Vec::new();
    for class in ["Directory", "Drive"] {
        let open = format!(r"{class}\shell\open\command");
        ways.push(Way(vec![
            (open.clone(), "", folder.clone()),
            // Empty, because Windows would start this instead of the command.
            (open, "DelegateExecute", empty()),
            // What a double-click does.
            (format!(r"{class}\shell"), "", Value::text("open")),
        ]));
        let explore = format!(r"{class}\shell\explore");
        ways.push(Way(vec![
            (format!(r"{explore}\command"), "", folder.clone()),
            (format!(r"{explore}\command"), "DelegateExecute", empty()),
            // For programs only. Without it the right-click menu shows a second "Open".
            (explore, "ProgrammaticAccessOnly", empty()),
        ]));
    }
    ways.push(Way(vec![
        (WIN_E.into(), "", Value::text(&format!("\"{program}\""))),
        (WIN_E.into(), "DelegateExecute", empty()),
    ]));
    ways
}

/// All keys we may have made, the deepest first.
fn keys(ways: &[Way]) -> Vec<&str> {
    let mut keys: Vec<&str> = Vec::new();
    for (key, ..) in ways.iter().flat_map(|way| &way.0) {
        keys.push(key);
        keys.extend(key.rmatch_indices('\\').map(|(at, _)| &key[..at]));
    }
    keys.sort_unstable();
    keys.dedup();
    // A key comes after the ones it is in.
    keys.reverse();
    keys
}

#[cfg(test)]
#[path = "../../tests/unit/shell/takeover.rs"]
mod tests;
