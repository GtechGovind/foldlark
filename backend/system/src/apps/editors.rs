//! The code editors on this PC, for "Open in editor".
//!
//! Only programs from the list below are ever started, so a settings file from elsewhere can name one of them
//! and nothing else.

use std::path::{Path, PathBuf};

use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Windows,
};

use crate::folders::known_folder;

/// An editor that is installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Editor {
    /// Its short name in the settings file.
    pub id: &'static str,
    /// Its own name, the same in every language.
    pub name: &'static str,
    /// It can show a whole folder.
    pub opens_folders: bool,
}

enum Root {
    /// Programs that one user installed for themselves.
    User,
    Programs,
    Programs32,
    Windows,
}
use Root::{Programs, Programs32, User};

struct Known {
    editor: Editor,
    places: &'static [(Root, &'static str)],
}

const fn known(
    id: &'static str,
    name: &'static str,
    opens_folders: bool,
    places: &'static [(Root, &'static str)],
) -> Known {
    Known { editor: Editor { id, name, opens_folders }, places }
}

/// The first one found is used until the user chooses. Notepad is on every PC, so it comes last.
const KNOWN: [Known; 10] = [
    known(
        "vscode",
        "Visual Studio Code",
        true,
        &[(User, r"Programs\Microsoft VS Code\Code.exe"), (Programs, r"Microsoft VS Code\Code.exe")],
    ),
    known("cursor", "Cursor", true, &[(User, r"Programs\cursor\Cursor.exe"), (Programs, r"cursor\Cursor.exe")]),
    known("windsurf", "Windsurf", true, &[(User, r"Programs\Windsurf\Windsurf.exe")]),
    known("zed", "Zed", true, &[(User, r"Programs\Zed\Zed.exe")]),
    known(
        "vscodium",
        "VSCodium",
        true,
        &[(User, r"Programs\VSCodium\VSCodium.exe"), (Programs, r"VSCodium\VSCodium.exe")],
    ),
    known(
        "sublime",
        "Sublime Text",
        true,
        &[(Programs, r"Sublime Text\sublime_text.exe"), (Programs, r"Sublime Text 3\sublime_text.exe")],
    ),
    known("vim", "Neovim", true, &[(Programs, r"Neovim\bin\nvim-qt.exe")]),
    known(
        "notepad++",
        "Notepad++",
        false,
        &[(Programs, r"Notepad++\notepad++.exe"), (Programs32, r"Notepad++\notepad++.exe")],
    ),
    known("emacs", "Emacs", true, &[(Programs, r"Emacs\bin\runemacs.exe")]),
    known("notepad", "Notepad", false, &[(Root::Windows, r"System32\notepad.exe")]),
];

/// The editors on this PC, best first. Looks at a handful of places on the disk.
pub fn editors() -> Vec<Editor> {
    KNOWN.iter().filter(|known| program(known).is_some()).map(|known| known.editor).collect()
}

/// The editor for `item` and its program: the one the user chose, or the first that fits.
pub(crate) fn editor_for(chosen: &str, is_folder: bool) -> Option<(Editor, PathBuf)> {
    let fits = |known: &&Known| known.editor.opens_folders || !is_folder;
    let first = KNOWN.iter().filter(|known| known.editor.id == chosen);
    let program = |known: &Known| Some((known.editor, program(known)?));
    first.chain(&KNOWN).filter(fits).find_map(program)
}

fn program(known: &Known) -> Option<PathBuf> {
    program_in(known, &|root| {
        let folder = match root {
            Root::User => &FOLDERID_LocalAppData,
            Root::Programs => &FOLDERID_ProgramFiles,
            Root::Programs32 => &FOLDERID_ProgramFilesX86,
            Root::Windows => &FOLDERID_Windows,
        };
        known_folder(folder).ok()
    })
}

fn program_in(known: &Known, folder: &dyn Fn(&Root) -> Option<PathBuf>) -> Option<PathBuf> {
    let places = known.places.iter().filter_map(|(root, rest)| Some(folder(root)?.join(Path::new(rest))));
    places.into_iter().find(|program| program.is_file())
}

#[cfg(test)]
#[path = "../../tests/unit/apps/editors.rs"]
mod tests;
