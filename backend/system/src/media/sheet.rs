//! What a file says about itself, such as the camera, the artist or the number of pages, in Windows' own words.
//!
//! Windows asks a handler for each kind of file. Those of other programs do not run inside the app.

use std::{env, path::Path};

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        UI::Shell::PropertiesSystem::{
            GPS_DEFAULT, IPropertyStore, PDFF_DEFAULT, PSFormatForDisplayAlloc, PSGetPropertyKeyFromName,
            SHGetPropertyStoreFromParsingName,
        },
    },
    core::HSTRING,
};

use super::{MediaError, file::open_shared};
use crate::{
    operations::{on_com_thread, shell_path, take_text},
    shell::registry::Key,
};

const HANDLERS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\PropertySystem\PropertyHandlers";

/// Gives each of `names`, such as "System.Title", as Windows shows it. Empty for what the file does not say.
///
/// A file that is only in the cloud is not read.
pub fn read_sheet(path: &Path, names: &[&str]) -> Result<Vec<String>, MediaError> {
    drop(open_shared(path)?);
    if !has_safe_handler(path) {
        return Ok(vec![String::new(); names.len()]);
    }
    on_com_thread(|| {
        let path = HSTRING::from(shell_path(path)?.as_path());
        // SAFETY: the text lives through the call, and COM is ready on this thread.
        let store: IPropertyStore = unsafe { SHGetPropertyStoreFromParsingName(&path, None, GPS_DEFAULT) }?;
        Ok(names.iter().map(|name| shown(&store, name).unwrap_or_default()).collect())
    })?
}

fn shown(store: &IPropertyStore, name: &str) -> Option<String> {
    let mut key = PROPERTYKEY::default();
    // SAFETY: everything lives through the calls, and `take_text` frees the text of Windows.
    let text = unsafe {
        PSGetPropertyKeyFromName(&HSTRING::from(name), &mut key).ok()?;
        let value = store.GetValue(&key).ok().filter(|value| !value.is_empty())?;
        take_text(PSFormatForDisplayAlloc(&key, &value, PDFF_DEFAULT).ok()?)
    };
    // Windows adds signs that turn the direction of writing, which our own texts do not need.
    Some(text.to_string_lossy().replace(['\u{200e}', '\u{200f}', '\u{202a}', '\u{202c}'], ""))
}

/// Whether the part that reads this kind of file belongs to Windows or Office, where only an administrator can
/// put something.
pub(super) fn has_safe_handler(path: &Path) -> bool {
    let program = || {
        let ending = path.extension()?.to_str()?;
        let handler = Key::of_pc().read(&format!(r"{HANDLERS}\.{ending}"), "").ok()??.as_text()?;
        Key::of_classes().read(&format!(r"CLSID\{handler}\InprocServer32"), "").ok()??.as_text()
    };
    program().is_some_and(|program| is_safe_place(&expanded(&program)))
}

/// Some programs are written as `%SystemRoot%\system32\...`.
fn expanded(program: &str) -> String {
    let variable = program.strip_prefix('%').and_then(|rest| rest.split_once('%'));
    let whole = variable.and_then(|(name, rest)| Some(format!("{}{rest}", env::var(name).ok()?)));
    whole.unwrap_or_else(|| program.into())
}

fn is_safe_place(program: &str) -> bool {
    let program = program.trim_matches('"').to_lowercase();
    let is_below = |variable: &str| {
        env::var(variable).is_ok_and(|folder| program.starts_with(&format!("{}\\", folder.to_lowercase())))
    };
    let is_office = program.contains(r"\microsoft shared\") || program.contains(r"\microsoft office");
    // A path that goes up again could end anywhere.
    !program.contains("..")
        && (is_below("SystemRoot") || is_office && (is_below("ProgramFiles") || is_below("ProgramFiles(x86)")))
}

#[cfg(test)]
#[path = "../../tests/unit/media/sheet.rs"]
mod tests;
