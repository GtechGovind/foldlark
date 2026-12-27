//! The apps for "Open with".

use std::path::Path;

use windows::{
    Win32::{
        System::Com::IDataObject,
        UI::Shell::{
            ASSOC_FILTER_RECOMMENDED, BHID_DataObject, IAssocHandler, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO,
            SHAssocEnumHandlers, SHOpenWithDialog,
        },
    },
    core::{HSTRING, PCWSTR},
};

use super::{ShellError, launch::logged};
use crate::operations::{item_at, on_com_thread, shell_path, take_text};

/// An app that can open a kind of file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The name to show.
    pub name: String,
    /// Windows' name for it, often the path of its program. Give it back to [`open_with`].
    pub id: String,
}

/// The apps Windows suggests for this kind of file, best first. The file is not opened.
pub fn apps_for(path: &Path) -> Result<Vec<App>, ShellError> {
    on_com_thread(|| Ok(handlers(path)?.iter().filter_map(app).collect()))?
}

/// Opens `path` with an app from [`apps_for`].
pub fn open_with(path: &Path, id: &str) -> Result<(), ShellError> {
    logged(|| {
        std::fs::symlink_metadata(path)?;
        on_com_thread(|| {
            let handlers = handlers(path)?;
            let handler = handlers.iter().find(|handler| app(handler).is_some_and(|app| app.id == id));
            // SAFETY: this is a COM thread, and all objects live through the calls.
            unsafe {
                let file: IDataObject = item_at(path)?.BindToHandler(None, &BHID_DataObject)?;
                Ok(handler.ok_or(ShellError::NoApp)?.Invoke(&file)?)
            }
        })?
    })
}

/// Shows Windows' own app chooser and opens the file with the answer.
///
/// This is also how the user sets a default app: Windows lets no other program change it.
pub fn choose_app(path: &Path) -> Result<(), ShellError> {
    logged(|| ask_for_app(path))
}

/// [`choose_app`] without its own log lines, for when opening already writes them.
pub(super) fn ask_for_app(path: &Path) -> Result<(), ShellError> {
    on_com_thread(|| {
        let file = HSTRING::from(shell_path(path)?.as_path());
        let question = OPENASINFO {
            pcszFile: PCWSTR(file.as_ptr()),
            pcszClass: PCWSTR::null(),
            oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
        };
        // SAFETY: `question` and the text it points to live through the call.
        Ok(unsafe { SHOpenWithDialog(None, &question) }?)
    })?
}

/// The caller must be on a COM thread.
fn handlers(path: &Path) -> Result<Vec<IAssocHandler>, ShellError> {
    let ending = path.extension().ok_or(ShellError::NoApp)?;
    let ending = HSTRING::from(format!(".{}", ending.to_string_lossy()));
    // SAFETY: the text lives through the call.
    let list = unsafe { SHAssocEnumHandlers(&ending, ASSOC_FILTER_RECOMMENDED) }?;
    Ok(std::iter::from_fn(|| {
        let mut next = [None];
        // SAFETY: `next` has room for the one handler we ask for.
        unsafe { list.Next(&mut next, None) }.ok()?;
        next[0].take()
    })
    .collect())
}

fn app(handler: &IAssocHandler) -> Option<App> {
    // SAFETY: the handler is alive, and `take_text` frees both texts.
    let (name, id) = unsafe { (take_text(handler.GetUIName().ok()?), take_text(handler.GetName().ok()?)) };
    Some(App { name: name.to_string_lossy().into_owned(), id: id.to_string_lossy().into_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_files_have_an_app_with_a_name() {
        let apps = apps_for(Path::new("notes.txt")).unwrap();
        assert!(!apps.is_empty());
        assert!(apps.iter().all(|app| !app.name.is_empty() && !app.id.is_empty()));
    }

    #[test]
    fn a_file_without_an_ending_has_no_list() {
        assert_eq!(apps_for(Path::new("LICENSE")), Err(ShellError::NoApp));
    }
}
