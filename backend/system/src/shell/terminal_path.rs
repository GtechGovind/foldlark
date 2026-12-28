//! The folders in which a terminal looks for commands, for this user only.
//!
//! Many programs write to this one value, so everything in it that is not ours stays as it is.

use std::path::Path;

use windows::{
    Win32::{
        Foundation::{ERROR_INVALID_DATA, ERROR_INVALID_NAME, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE},
    },
    core::{Error, Result, w},
};

use super::registry::{Key, Value};

const ENVIRONMENT: &str = "Environment";
const PATH: &str = "Path";
/// How long one window may take to hear the news.
const TELL_LIMIT_MS: u32 = 1000;

/// Whether a terminal finds the commands in `folder`. `root` is the user's registry, or a test's own key.
pub fn has(root: &Key, folder: &Path) -> Result<bool> {
    let folder = entry(folder)?;
    Ok(read(root)?.is_some_and(|(_, path)| path.split(';').any(|one| is_same(one, &folder))))
}

/// Lets a terminal find the commands in `folder`, after all others, so that none of them changes its meaning.
pub fn add(root: &Key, folder: &Path) -> Result<()> {
    if has(root, folder)? {
        return Ok(());
    }
    let folder = entry(folder)?;
    let value = match read(root)? {
        Some((old, path)) if path.is_empty() => old.with_text(&folder),
        Some((old, path)) => old.with_text(&format!("{path};{folder}")),
        None => Value::expandable(&folder),
    };
    root.write(ENVIRONMENT, PATH, Some(&value))
}

/// Takes `folder` out again, and nothing else.
pub fn remove(root: &Key, folder: &Path) -> Result<()> {
    if !has(root, folder)? {
        return Ok(());
    }
    let folder = entry(folder)?;
    let Some((old, path)) = read(root)? else { return Ok(()) };
    let left = path.split(';').filter(|one| !is_same(one, &folder)).collect::<Vec<_>>().join(";");
    // Without anything left there was no value before us.
    let value = (!left.is_empty()).then(|| old.with_text(&left));
    root.write(ENVIRONMENT, PATH, value.as_ref())
}

/// Tells Windows, so that terminals opened from now on know it. Those that are open do not.
pub fn tell_windows() {
    let what = w!("Environment");
    // SAFETY: the text lives as long as the program. A window that hangs is not waited for.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(what.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            TELL_LIMIT_MS,
            None,
        )
    };
}

/// The value and its text. An error when it is not text: then we must not write over it.
fn read(root: &Key) -> Result<Option<(Value, String)>> {
    let Some(value) = root.read(ENVIRONMENT, PATH)? else { return Ok(None) };
    let text = value.as_text().ok_or_else(|| Error::from(ERROR_INVALID_DATA))?;
    Ok(Some((value, text)))
}

/// How `folder` stands in the list. One with a `;` in its name would be two.
fn entry(folder: &Path) -> Result<String> {
    let text = folder.to_str().filter(|text| folder.is_absolute() && !text.contains(';'));
    text.map(|text| text.trim_end_matches('\\').to_owned()).ok_or_else(|| ERROR_INVALID_NAME.into())
}

fn is_same(one: &str, folder: &str) -> bool {
    one.trim().trim_matches('"').trim_end_matches('\\').to_lowercase() == folder.to_lowercase()
}

#[cfg(test)]
#[path = "../../tests/unit/shell/terminal_path.rs"]
mod tests;
