//! Special folders, as Windows itself knows them.

use std::{ffi::OsString, fs, io, os::windows::ffi::OsStringExt, path::PathBuf};

use backend_core::operations::danger::ProtectedPlaces;
use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_UserProfiles,
            FOLDERID_Windows, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
        },
    },
    core::{GUID, PWSTR},
};

/// The folders that Windows and its users cannot do without.
///
/// Not read from environment variables, which any program of the user can set for a program with admin rights.
pub fn places_of_windows() -> io::Result<ProtectedPlaces> {
    let place = |id| fs::canonicalize(known_folder(id)?);
    let users = place(&FOLDERID_UserProfiles)?;
    let homes = fs::read_dir(&users)?.filter_map(|home| Some(home.ok()?.path())).collect();
    Ok(ProtectedPlaces {
        system: vec![place(&FOLDERID_Windows)?],
        programs: vec![
            place(&FOLDERID_ProgramFiles)?,
            place(&FOLDERID_ProgramFilesX86)?,
            place(&FOLDERID_ProgramData)?,
        ],
        user: homes,
    })
}

/// Where only administrators can write: what the admin helper must remember.
pub fn admin_folder() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_ProgramFiles)?.join("Undofold"))
}

pub(crate) fn known_folder(id: &GUID) -> windows::core::Result<PathBuf> {
    // SAFETY: Windows gives text that ends with a zero, and we free it after copying.
    unsafe {
        let text: PWSTR = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let folder = PathBuf::from(OsString::from_wide(text.as_wide()));
        CoTaskMemFree(Some(text.0.cast()));
        Ok(folder)
    }
}
