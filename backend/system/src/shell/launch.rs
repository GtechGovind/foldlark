//! Opens a file the way a double-click does, and runs verbs such as Print.

use std::path::Path;

use backend_core::logs::{Job, events};
use windows::{
    Win32::UI::{
        Shell::{
            ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_NOTRUNCATE, ASSOCSTR, ASSOCSTR_COMMAND, ASSOCSTR_DELEGATEEXECUTE,
            ASSOCSTR_DROPTARGET, AssocQueryStringW, SEE_MASK_CLASSNAME, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
            ShellExecuteExW,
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
}

impl Verb {
    const ALL: [Self; 5] = [Self::Edit, Self::Print, Self::Play, Self::SetAsWallpaper, Self::PinToHome];

    /// Windows' own name for it, which is the same in every language.
    fn name(self) -> PCWSTR {
        match self {
            Self::Edit => w!("edit"),
            Self::Print => w!("print"),
            Self::Play => w!("play"),
            Self::SetAsWallpaper => w!("setdesktopwallpaper"),
            Self::PinToHome => w!("pintohome"),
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

/// Runs a verb that [`offered_verbs`] returned for this path.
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
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // This thread ends right after the call, so Windows must finish its work before returning.
        fMask: SEE_MASK_NOASYNC | if kind.is_null() { 0 } else { SEE_MASK_CLASSNAME },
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
mod tests {
    use super::*;

    #[test]
    fn only_verbs_windows_has_are_offered() {
        // These come with Windows itself. Nothing is started.
        assert!(offered_verbs(Path::new("picture.jpg")).contains(&Verb::SetAsWallpaper));
        assert!(offered_verbs(&std::env::temp_dir()).contains(&Verb::PinToHome));
        assert!(!offered_verbs(Path::new("notes.txt")).contains(&Verb::SetAsWallpaper));
        assert_eq!(offered_verbs(Path::new("a.no-such-type-7f3a")), []);
        assert_eq!(offered_verbs(Path::new("no ending")), []);
    }

    #[test]
    fn a_missing_file_is_not_given_to_windows() {
        let missing = std::env::temp_dir().join("no-such-file-7f3a.txt");
        assert_eq!(open(&missing), Err(ShellError::NotFound));
        assert_eq!(run_verb(&missing, Verb::Print), Err(ShellError::NotFound));
    }
}
