//! Puts our app among the choices of Windows' AutoPlay for cameras, phones and memory cards.
//!
//! Only a choice is added. Which one Windows uses, or whether it asks, stays as the user set it in Windows.

use std::path::Path;

use windows::core::Result;

use super::registry::{Key, Value};

const PLACE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers";
/// Our choice has one name at every place.
const NAME: &str = "UndofoldImport";
/// A drive with pictures, a memory card of a camera, and a phone or camera without a letter.
const EVENTS: [&str; 3] =
    ["ShowPicturesOnArrival", "CameraMemoryOnArrival", r"WPD\Source\{EF2107D5-A52A-4243-A26B-62D4176D7603}"];

/// `words` is what the user reads in AutoPlay's list.
pub fn turn_on(root: &Key, program: &Path, words: &str) -> Result<()> {
    let handler = handler();
    let added = values(program, words)
        .iter()
        .try_for_each(|(name, value)| root.write(&handler, name, Some(value)))
        // Last, so that Windows never knows a choice that does nothing.
        .and_then(|()| EVENTS.iter().try_for_each(|event| root.write(&event_key(event), NAME, Some(&Value::text("")))));
    if added.is_err() {
        // The first error is the one to report.
        let _ = turn_off(root);
    }
    added
}

/// Takes it out again. What else is at these places belongs to others and stays.
pub fn turn_off(root: &Key) -> Result<()> {
    for event in EVENTS {
        root.write(&event_key(event), NAME, None)?;
    }
    root.remove_all(&handler())
}

/// Whether the choice is there and starts `program`.
pub fn is_on(root: &Key, program: &Path) -> Result<bool> {
    let ours = &values(program, "")[0];
    Ok(root.read(&handler(), ours.0)?.as_ref() == Some(&ours.1))
}

fn handler() -> String {
    format!(r"{PLACE}\Handlers\{NAME}")
}

fn event_key(event: &str) -> String {
    format!(r"{PLACE}\EventHandlers\{event}")
}

/// The first one starts our program. Windows' own helper runs it, as it does for phones that have no path.
fn values(program: &Path, words: &str) -> [(&'static str, Value); 5] {
    let program = program.display();
    [
        ("InitCmdLine", Value::text(&format!("\"{program}\" --import"))),
        ("ProgID", Value::text("Shell.HWEventHandlerShellExecute")),
        ("Action", Value::text(words)),
        ("Provider", Value::text("Undofold")),
        ("DefaultIcon", Value::text(&format!("{program},0"))),
    ]
}

#[cfg(test)]
#[path = "../../tests/unit/shell/autoplay.rs"]
mod tests;
