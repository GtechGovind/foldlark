//! What "New" can make: the kinds of files that Windows and other apps offer, and the user's own templates.

use std::{
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM},
        UI::Shell::{
            ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_FRIENDLYDOCNAME, AssocQueryStringW, FOLDERID_CommonTemplates,
            FOLDERID_Templates, FOLDERID_Windows,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use super::registry::Key;
use crate::folders::known_folder;

/// More than a menu can show.
const MOST: usize = 200;

/// One kind of new file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    /// To show, such as "Microsoft Word Document", or the name of the user's own file.
    pub name: String,
    /// With the dot, such as `.docx`. Empty when the user's own file has none.
    pub ending: String,
    pub content: TemplateContent,
    /// From the user's own folder.
    pub is_own: bool,
}

/// What is in the new file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemplateContent {
    Nothing,
    CopyOf(PathBuf),
    Bytes(Vec<u8>),
}

/// Where the user keeps their own templates.
pub fn template_folder() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_Templates)?)
}

/// All templates, those of Windows first, each group by name. Entries that would start a program are left out.
pub fn templates() -> Vec<Template> {
    let shared = [&FOLDERID_Templates, &FOLDERID_CommonTemplates].map(|id| known_folder(id).ok());
    let windows = known_folder(&FOLDERID_Windows).ok().map(|windows| windows.join("ShellNew"));
    let places: Vec<PathBuf> = shared.into_iter().chain([windows]).flatten().collect();
    let mut all = of_windows(&Key::of_file_types(), &places);
    let mut own = template_folder().map(|folder| own(&folder)).unwrap_or_default();
    // Office also puts its empty files there.
    own.retain(|template| all.iter().all(|other| other.content != template.content));
    for group in [&mut all, &mut own] {
        group.sort_by_key(|template| template.name.to_lowercase());
    }
    all.append(&mut own);
    all.truncate(MOST);
    all
}

/// What is registered below `types`. A file without a full path is looked for in `places`.
fn of_windows(types: &Key, places: &[PathBuf]) -> Vec<Template> {
    let endings = types.names().unwrap_or_default().into_iter().filter(|name| name.starts_with('.'));
    let template = |ending: String| {
        // Either for the ending itself, or for the app that opens it.
        let app = types.read(&ending, "").ok().flatten().and_then(|value| value.as_text());
        let with_app = app.filter(|app| !app.is_empty()).map(|app| format!(r"{ending}\{app}\ShellNew"));
        let content = [Some(format!(r"{ending}\ShellNew")), with_app]
            .into_iter()
            .flatten()
            .find_map(|key| content(types, &key, places))?;
        Some(Template { name: kind_name(&ending), ending, content, is_own: false })
    };
    endings.filter_map(template).collect()
}

fn content(types: &Key, key: &str, places: &[PathBuf]) -> Option<TemplateContent> {
    let value = |name| types.read(key, name).ok().flatten();
    // These start a program, such as the assistant for shortcuts.
    if value("Command").is_some() || value("Handler").is_some() {
        return None;
    }
    if let Some(file) = value("FileName").and_then(|file| file.as_text()) {
        let file = Path::new(&file);
        // Joining a full path gives that path.
        let found = places.iter().map(|place| place.join(file)).find(|file| file.is_absolute() && file.is_file());
        return found.map(TemplateContent::CopyOf);
    }
    if let Some(data) = value("Data") {
        return Some(TemplateContent::Bytes(data.into_bytes()));
    }
    value("NullFile").map(|_| TemplateContent::Nothing)
}

/// The plain files in the user's folder.
fn own(folder: &Path) -> Vec<Template> {
    let hidden = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_REPARSE_POINT;
    let template = |entry: fs::DirEntry| {
        let data = entry.metadata().ok()?;
        let path = entry.path();
        if !data.is_file() || data.file_attributes() & hidden.0 != 0 {
            return None;
        }
        let ending = path.extension().map(|ending| format!(".{}", ending.to_string_lossy())).unwrap_or_default();
        let name = path.file_stem()?.to_str()?.to_owned();
        Some(Template { name, ending, content: TemplateContent::CopyOf(path), is_own: true })
    };
    fs::read_dir(folder).into_iter().flatten().flatten().filter_map(template).collect()
}

/// What Windows calls files with this ending, or the ending itself.
fn kind_name(ending: &str) -> String {
    let mut name = [0; 260];
    let mut length = name.len() as u32;
    // SAFETY: the text lives through the call, and Windows is given the real length of `name`.
    let result = unsafe {
        let to = Some(PWSTR(name.as_mut_ptr()));
        let kind = HSTRING::from(ending);
        AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_FRIENDLYDOCNAME, &kind, PCWSTR::null(), to, &mut length)
    };
    // The length counts the zero at the end.
    let text = name.get(..(length as usize).saturating_sub(1)).map(String::from_utf16_lossy);
    text.filter(|text| result.is_ok() && !text.is_empty()).unwrap_or_else(|| ending.into())
}

#[cfg(test)]
#[path = "../../tests/unit/shell/templates.rs"]
mod tests;
