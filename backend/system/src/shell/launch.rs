//! Opens a file the way a double-click does, and runs verbs such as Print.

use std::path::Path;

use backend_core::logs::{Job, events};
use windows::{
    Win32::UI::{
        Shell::{
            ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_NOTRUNCATE, ASSOCSTR, ASSOCSTR_COMMAND, ASSOCSTR_DELEGATEEXECUTE,
            ASSOCSTR_DROPTARGET, AssocQueryStringW, SEE_MASK_CLASSNAME, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC,
            SHELLEXECUTEINFOW, ShellExecuteExW,
        },
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
    core::{HSTRING, PCWSTR, w},
};

use super::{ShellError, apps::ask_for_app};
use crate::operations::{on_com_thread, shell_path};

/// A standard thing to do with a file, besides opening it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Edit,
    Print,
    Play,
    SetAsWallpaper,
    /// Pins a folder to File Explorer's Home.
    PinToHome,
    /// Starts a program with admin rights, after Windows asked.
    RunAsAdmin,
    /// Starts a program as somebody else. Windows asks for the name and password, and we never see them.
    RunAsUser,
    /// Windows' own page about a file, folder or drive. There for all of them, so nobody has to ask.
    Properties,
}

impl Verb {
    /// What only some kinds of files have.
    const ALL: [Self; 7] =
        [Self::Edit, Self::Print, Self::Play, Self::SetAsWallpaper, Self::PinToHome, Self::RunAsAdmin, Self::RunAsUser];

    /// Windows' own name for it, which is the same in every language.
    fn name(self) -> PCWSTR {
        match self {
            Self::Edit => w!("edit"),
            Self::Print => w!("print"),
            Self::Play => w!("play"),
            Self::SetAsWallpaper => w!("setdesktopwallpaper"),
            Self::PinToHome => w!("pintohome"),
            Self::RunAsAdmin => w!("runas"),
            Self::RunAsUser => w!("runasuser"),
            Self::Properties => w!("properties"),
        }
    }
}

/// Opens `path` with its default app. When there is none, Windows shows its own app chooser.
///
/// Windows still warns about programs from the internet.
pub fn open(path: &Path) -> Result<(), ShellError> {
    logged(|| {
        std::fs::symlink_metadata(path)?;
        match on_com_thread(|| execute(path, PCWSTR::null(), PCWSTR::null()))? {
            Err(ShellError::NoApp) => ask_for_app(path),
            result => result,
        }
    })
}

/// Opens `path` with the app for text files, whatever its ending is.
pub fn open_as_text(path: &Path) -> Result<(), ShellError> {
    logged(|| on_com_thread(|| execute(path, PCWSTR::null(), w!(".txt")))?)
}

/// Runs a verb that [`offered_verbs`] returned for this path, or [`Verb::Properties`].
pub fn run_verb(path: &Path, verb: Verb) -> Result<(), ShellError> {
    logged(|| {
        std::fs::symlink_metadata(path)?;
        on_com_thread(|| execute(path, verb.name(), PCWSTR::null()))?
    })
}

/// The verbs Windows has for this kind of file. Reads only settings, so it is quick.
pub fn offered_verbs(path: &Path) -> Vec<Verb> {
    let kind = if path.is_dir() {
        HSTRING::from("Folder")
    } else {
        match path.extension() {
            Some(ending) => HSTRING::from(format!(".{}", ending.to_string_lossy())),
            None => return Vec::new(),
        }
    };
    // A verb starts a program, or a part of Windows in one of two ways.
    let ways = [ASSOCSTR_COMMAND, ASSOCSTR_DELEGATEEXECUTE, ASSOCSTR_DROPTARGET];
    Verb::ALL.into_iter().filter(|verb| ways.iter().any(|way| has(&kind, *verb, *way))).collect()
}

fn has(kind: &HSTRING, verb: Verb, way: ASSOCSTR) -> bool {
    let mut length = 0;
    // SAFETY: the texts live through the call. Without a buffer Windows only gives the length.
    let result = unsafe {
        AssocQueryStringW(ASSOCF_NOTRUNCATE | ASSOCF_INIT_IGNOREUNKNOWN, way, kind, verb.name(), None, &mut length)
    };
    result.is_ok() && length > 1
}

/// With a `kind`, the file is treated as if it had that ending.
fn execute(path: &Path, verb: PCWSTR, kind: PCWSTR) -> Result<(), ShellError> {
    let path = &shell_path(path)?;
    let file = HSTRING::from(path.as_path());
    // Programs expect to start in their own folder.
    let folder = HSTRING::from(path.parent().unwrap_or(path));
    // Windows itself does the ones that are not a program, such as Properties, and only finds them this way.
    let how = if kind.is_null() { SEE_MASK_INVOKEIDLIST } else { SEE_MASK_CLASSNAME };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // This thread ends right after the call, so Windows must finish its work before returning.
        fMask: SEE_MASK_NOASYNC | how,
        lpClass: kind,
        lpVerb: verb,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` has its size set, and the texts it points to live through the call.
    Ok(unsafe { ShellExecuteExW(&mut info) }?)
}

/// Logs one try to open something. Saying no to Windows' own question counts as cancelled.
pub(super) fn logged(work: impl FnOnce() -> Result<(), ShellError>) -> Result<(), ShellError> {
    let job = Job::start(events::FILE_OPEN);
    let result = work();
    match result {
        Ok(()) => job.done(None),
        Err(ShellError::Cancelled) => drop(job),
        Err(reason) => job.failed(reason.code()),
    }
    result
}

#[cfg(test)]
#[path = "../../tests/unit/shell/launch.rs"]
mod tests;
