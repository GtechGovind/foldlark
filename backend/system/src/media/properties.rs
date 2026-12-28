//! What Windows can say about files in a list: the names of all its details, and their texts for many files.

use std::{
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use windows::{
    Win32::UI::Shell::PropertiesSystem::{
        GPS_DEFAULT, GPS_FASTPROPERTIESONLY, IPropertyDescription, IPropertyDescriptionList, PDEF_COLUMN,
        PSEnumeratePropertyDescriptions,
    },
    core::Interface,
};

use super::{
    MediaError,
    details::{has_safe_handler, open_store, plain_text, read},
};
use crate::{
    folders::{is_only_in_cloud, long_path},
    operations::on_com_thread,
};

/// A detail that a list can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    /// Windows' own name for it, which is the same in every language.
    pub name: String,
    /// What Windows calls it for people, in their language.
    pub label: String,
}

/// Every detail that Windows offers as a column, by its label.
pub fn all_properties() -> Result<Vec<Property>, MediaError> {
    let list = || {
        let mut list = std::ptr::null_mut();
        // SAFETY: `list` gets a counted object of the type we ask for, which `from_raw` takes over.
        let list = unsafe {
            PSEnumeratePropertyDescriptions(PDEF_COLUMN, &IPropertyDescriptionList::IID, &mut list)?;
            IPropertyDescriptionList::from_raw(list)
        };
        // SAFETY: only reads, and every text is freed by `plain_text`.
        let count = unsafe { list.GetCount() }?;
        let property = |at| unsafe {
            let about: IPropertyDescription = list.GetAt(at).ok()?;
            let (name, label) = (about.GetCanonicalName().ok()?, about.GetDisplayName().ok()?);
            Some(Property { name: plain_text(name), label: plain_text(label) })
        };
        let mut all: Vec<_> = (0..count).filter_map(property).filter(|property| !property.label.is_empty()).collect();
        all.sort_by_cached_key(|property| (property.label.to_lowercase(), property.name.clone()));
        Ok(all)
    };
    on_com_thread(list)?
}

/// Reads the details called `names` of each file and gives them to `tell` with its number, as Windows shows them. What
/// a file does not say is empty. It ends early when `tell` gives false.
///
/// Files that are only in the cloud are not read. Handlers of other programs do not run, so files of their kinds say
/// only what the disk knows, as folders do.
pub fn read_properties(
    files: &[(usize, PathBuf)],
    names: &[&str],
    tell: impl Fn(usize, Vec<String>) -> bool + Send,
) -> Result<(), MediaError> {
    on_com_thread(move || {
        for (number, path) in files {
            if !tell(*number, texts(path, names).unwrap_or_else(|_| vec![String::new(); names.len()])) {
                return;
            }
        }
    })?;
    Ok(())
}

fn texts(path: &Path, names: &[&str]) -> Result<Vec<String>, MediaError> {
    // The long form of the path only for our own look at it. The shell cannot read that form.
    let data = long_path(path).unwrap_or_else(|_| path.into()).symlink_metadata()?;
    if is_only_in_cloud(data.file_attributes()) {
        return Err(MediaError::CloudOnly);
    }
    let is_safe = data.is_file() && has_safe_handler(path);
    let store = open_store(path, if is_safe { GPS_DEFAULT } else { GPS_FASTPROPERTIESONLY })?;
    Ok(names.iter().map(|name| read(&store, None, name).map(|detail| detail.shown).unwrap_or_default()).collect())
}

#[cfg(test)]
#[path = "../../tests/unit/media/properties.rs"]
mod tests;
