//! Details inside a file, such as title, artist and rating, read and written through Windows.
//!
//! Windows asks a handler for each kind of file. Handlers of other programs do not run inside the app. Those of
//! Windows and of Microsoft Office do.

use std::{env, path::Path};

use backend_core::operations::edits::Field;
use windows::{
    Win32::{
        Foundation::{PROPERTYKEY, S_OK},
        System::{
            Com::{
                CoTaskMemFree,
                StructuredStorage::{
                    InitPropVariantFromStringVector, PROPVARIANT, PropVariantToStringAlloc,
                    PropVariantToStringVectorAlloc,
                },
            },
            Registry::{HKEY_CLASSES_ROOT, HKEY_LOCAL_MACHINE},
        },
        UI::Shell::PropertiesSystem::{
            GETPROPERTYSTOREFLAGS, GPS_DEFAULT, GPS_HANDLERPROPERTIESONLY, GPS_READWRITE, IPropertyDescription,
            IPropertyStore, IPropertyStoreCapabilities, PDFF_DEFAULT, PDTF_MULTIPLEVALUES, PSCoerceToCanonicalValue,
            PSFormatForDisplayAlloc, PSGetPropertyDescription, PSGetPropertyKeyFromName,
            SHGetPropertyStoreFromParsingName,
        },
    },
    core::{HSTRING, Interface, PWSTR},
};

use super::{MediaError, file::open_shared};
use crate::{
    operations::{OperationError, change_safely, on_com_thread, shell_path, take_text},
    shell::registry_text,
};

/// Between the values of a detail that can have several, such as tags.
const BETWEEN: &str = "; ";

/// One detail of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    /// Windows' own name for it, which is the same in every language.
    pub name: String,
    /// As it is written, to change it. `None` when the file does not say.
    pub value: Option<String>,
    /// As Windows shows it, such as "3 min" for a length.
    pub shown: String,
    /// The file can keep another value.
    pub can_change: bool,
}

/// Reads the details called `names`. Empty when no handler of Windows knows this kind of file.
///
/// A file that is only in the cloud is not read.
pub fn read_details(path: &Path, names: &[&str]) -> Result<Vec<Detail>, MediaError> {
    drop(open_shared(path)?);
    if !has_safe_handler(path) {
        return Ok(Vec::new());
    }
    on_com_thread(|| {
        let store = open_store(path, GPS_DEFAULT)?;
        let can: Option<IPropertyStoreCapabilities> = store.cast().ok();
        Ok(names.iter().filter_map(|name| read(&store, can.as_ref(), name)).collect())
    })?
}

/// Gives the file new details. All of them are written, or the file stays as it was.
pub(crate) fn write_details(path: &Path, details: &[(&str, Option<&str>)]) -> Result<(), OperationError> {
    if !has_safe_handler(path) {
        return Err(OperationError::NotKept);
    }
    change_safely(path, &|copy| on_com_thread(|| fill(copy, details))?)
}

/// Writes the details, and reads them back to be sure.
fn fill(path: &Path, details: &[(&str, Option<&str>)]) -> Result<(), OperationError> {
    let not_kept = |_| OperationError::NotKept;
    let store = open_store(path, GPS_READWRITE | GPS_HANDLERPROPERTIESONLY).map_err(not_kept)?;
    for (name, value) in details {
        let key = key_of(name).ok_or(OperationError::NotKept)?;
        let value = to_windows(&key, *value).map_err(not_kept)?;
        // SAFETY: `key` and `value` live through the call.
        unsafe { store.SetValue(&key, &value) }.map_err(not_kept)?;
    }
    // SAFETY: no arguments.
    unsafe { store.Commit() }.map_err(not_kept)?;
    drop(store);
    let store = open_store(path, GPS_HANDLERPROPERTIESONLY).map_err(not_kept)?;
    let is_kept = |(name, wanted): &(&str, Option<&str>)| {
        let kept = read(&store, None, name).and_then(|detail| detail.value);
        Field::Detail((*name).into()).is_same(kept.as_deref(), *wanted)
    };
    if details.iter().all(is_kept) { Ok(()) } else { Err(OperationError::NotKept) }
}

pub(super) fn open_store(path: &Path, flags: GETPROPERTYSTOREFLAGS) -> windows::core::Result<IPropertyStore> {
    let path = HSTRING::from(shell_path(path)?.as_path());
    // SAFETY: the text lives through the call, and COM is ready on this thread.
    unsafe { SHGetPropertyStoreFromParsingName(&path, None, flags) }
}

fn key_of(name: &str) -> Option<PROPERTYKEY> {
    let mut key = PROPERTYKEY::default();
    // SAFETY: `key` is valid for Windows to fill, and the name lives through the call.
    unsafe { PSGetPropertyKeyFromName(&HSTRING::from(name), &mut key) }.ok()?;
    Some(key)
}

pub(super) fn read(store: &IPropertyStore, can: Option<&IPropertyStoreCapabilities>, name: &str) -> Option<Detail> {
    let key = key_of(name)?;
    // SAFETY: only reads, and `key` lives through the calls.
    let (value, can_change) =
        unsafe { (store.GetValue(&key).ok()?, can.is_some_and(|can| can.IsPropertyWritable(&key) == S_OK)) };
    let text = if value.is_empty() { None } else { text_of(&value).filter(|text| !text.is_empty()) };
    let shown = if text.is_none() {
        String::new()
    } else {
        // SAFETY: `key` and `value` live through the call, and the text is freed by `take_text`.
        unsafe { PSFormatForDisplayAlloc(&key, &value, PDFF_DEFAULT) }.map(plain_text).unwrap_or_default()
    };
    Some(Detail { name: name.into(), value: text, shown, can_change })
}

/// Windows adds signs that turn the direction of writing, which our own texts do not need.
pub(super) fn plain_text(text: PWSTR) -> String {
    let text = take_text(text).to_string_lossy().into_owned();
    text.replace(['\u{200e}', '\u{200f}', '\u{202a}', '\u{202c}'], "")
}

fn text_of(value: &PROPVARIANT) -> Option<String> {
    let (mut texts, mut count) = (std::ptr::null_mut::<PWSTR>(), 0);
    // SAFETY: Windows gives `count` texts in a list. Each one and the list are freed here, once.
    unsafe {
        if PropVariantToStringVectorAlloc(value, &mut texts, &mut count).is_ok() && !texts.is_null() {
            let all: Vec<String> = std::slice::from_raw_parts(texts, count as usize)
                .iter()
                .map(|text| take_text(*text).to_string_lossy().into_owned())
                .collect();
            CoTaskMemFree(Some(texts.cast()));
            return Some(all.join(BETWEEN));
        }
        PropVariantToStringAlloc(value).ok().map(|text| take_text(text).to_string_lossy().into_owned())
    }
}

/// The text as Windows keeps this detail: a number, a date, a text or a list of them.
fn to_windows(key: &PROPERTYKEY, value: Option<&str>) -> windows::core::Result<PROPVARIANT> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(PROPVARIANT::default());
    };
    let mut kind = std::ptr::null_mut();
    // SAFETY: `kind` gets a counted object of the type we ask for, which `from_raw` takes over.
    let has_many = unsafe {
        PSGetPropertyDescription(key, &IPropertyDescription::IID, &mut kind)?;
        IPropertyDescription::from_raw(kind).GetTypeFlags(PDTF_MULTIPLEVALUES)? == PDTF_MULTIPLEVALUES
    };
    let mut value = if has_many {
        let parts: Vec<HSTRING> =
            value.split(';').map(str::trim).filter(|part| !part.is_empty()).map(HSTRING::from).collect();
        let texts: Vec<_> = parts.iter().map(|part| windows::core::PCWSTR(part.as_ptr())).collect();
        // SAFETY: the texts live through the call, which copies them.
        unsafe { InitPropVariantFromStringVector(Some(&texts)) }?
    } else {
        PROPVARIANT::from(value)
    };
    // SAFETY: `value` is valid, and Windows replaces it with the right type.
    unsafe { PSCoerceToCanonicalValue(key, &mut value) }?;
    Ok(value)
}

/// Whether the program part that reads this kind of file belongs to Windows or Office.
pub(super) fn has_safe_handler(path: &Path) -> bool {
    let Some(ending) = path.extension().and_then(|ending| ending.to_str()) else { return false };
    let handlers = r"SOFTWARE\Microsoft\Windows\CurrentVersion\PropertySystem\PropertyHandlers";
    let Some(handler) = registry_text(HKEY_LOCAL_MACHINE, &format!(r"{handlers}\.{ending}")) else { return false };
    let Some(program) = registry_text(HKEY_CLASSES_ROOT, &format!(r"CLSID\{handler}\InprocServer32")) else {
        return false;
    };
    is_safe_place(Path::new(&program))
}

/// Only an administrator can put something there.
fn is_safe_place(program: &Path) -> bool {
    if program.components().any(|part| part.as_os_str() == "..") {
        return false;
    }
    let is_below = |variable: &str| {
        env::var_os(variable).is_some_and(|folder| {
            let folder = Path::new(&folder).components();
            let mut parts = program.components();
            folder
                .into_iter()
                .all(|part| parts.next().is_some_and(|other| part.as_os_str().eq_ignore_ascii_case(other)))
        })
    };
    let is_shared = program.components().any(|part| part.as_os_str().eq_ignore_ascii_case("Microsoft Shared"));
    is_below("SystemRoot") || is_shared && (is_below("ProgramFiles") || is_below("ProgramFiles(x86)"))
}

#[cfg(test)]
#[path = "../../tests/unit/media/details.rs"]
mod tests;
