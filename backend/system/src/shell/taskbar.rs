//! The app's icon on the taskbar: the list of its right click, and how far the work is.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, MAX_PATH},
        Storage::EnhancedStorage::PKEY_Title,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Threading::GetCurrentProcessId,
        },
        UI::{
            Shell::{
                Common::{IObjectArray, IObjectCollection},
                DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, ITaskbarList3,
                PropertiesSystem::IPropertyStore,
                ShellLink, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, TaskbarList,
            },
            WindowsAndMessaging::{EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible},
        },
    },
    core::{BOOL, HSTRING, Interface, Result, w},
};

use super::ShellError;
use crate::media::use_com;

/// What the icon shows of running work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskbarProgress {
    #[default]
    None,
    /// How much there is to do is not known yet.
    Busy,
    /// Thousandths that are done.
    Part(u16),
    /// It waits for an answer.
    Waits(u16),
    /// Something went wrong.
    Problem,
}

/// One heading of the list, with folders to open.
pub struct JumpGroup {
    pub title: String,
    pub folders: Vec<PathBuf>,
}

/// Replaces the list of the icon that belongs to `app`, its id for Windows. Returns the folders the user has taken off it since the last time.
/// Those are left out now, because Windows refuses a list that brings them back.
pub fn set_jump_list(app: &str, groups: &[JumpGroup]) -> std::result::Result<Vec<PathBuf>, ShellError> {
    let (list, removed) = begin(app, groups)?;
    // SAFETY: the list was begun and filled above.
    unsafe { list.CommitList()? };
    Ok(removed)
}

/// Everything but the last step, which makes it count.
fn begin(app: &str, groups: &[JumpGroup]) -> std::result::Result<(ICustomDestinationList, Vec<PathBuf>), ShellError> {
    use_com();
    let program = std::env::current_exe()?;
    // SAFETY: all texts outlive their calls, and the numbers belong to us.
    unsafe {
        let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        list.SetAppID(&HSTRING::from(app))?;
        let mut room = 0;
        let removed: IObjectArray = list.BeginList(&mut room)?;
        let removed: Vec<PathBuf> =
            (0..removed.GetCount()?).filter_map(|at| folder_of(&removed.GetAt::<IShellLinkW>(at).ok()?)).collect();
        for group in groups {
            let links: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
            let folders = group.folders.iter().filter(|folder| !removed.contains(folder));
            // Windows shows only so many, and the first group must not take all places.
            let mut count = 0;
            for folder in folders.take(room as usize) {
                links.AddObject(&link(&program, folder)?)?;
                count += 1;
            }
            if count > 0 {
                // Windows says no when the user has switched off recent items for all apps. The other group may work.
                let _ = list.AppendCategory(&HSTRING::from(&group.title), &links.cast::<IObjectArray>()?);
            }
        }
        Ok((list, removed))
    }
}

/// Starts the app with `folder`.
fn link(program: &Path, folder: &Path) -> Result<IShellLinkW> {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    // SAFETY: all texts outlive their calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(program))?;
        link.SetArguments(&HSTRING::from(quoted(&folder.to_string_lossy())))?;
        // Windows shows it when the pointer rests, and refuses a longer one.
        if folder.as_os_str().len() < MAX_PATH as usize {
            link.SetDescription(&HSTRING::from(folder))?;
        }
        // The usual folder of Windows. The folder itself is not asked, because it may be on a sleeping drive.
        link.SetIconLocation(w!(r"%SystemRoot%\System32\imageres.dll"), -3)?;
        let about: IPropertyStore = link.cast()?;
        about.SetValue(&PKEY_Title, &name.to_string_lossy().as_ref().into())?;
        about.Commit()?;
        Ok(link)
    }
}

fn folder_of(link: &IShellLinkW) -> Option<PathBuf> {
    let mut arguments = [0; 2048];
    // SAFETY: the buffer is passed with its length.
    unsafe { link.GetArguments(&mut arguments) }.ok()?;
    let length = arguments.iter().position(|unit| *unit == 0)?;
    let text = String::from_utf16(&arguments[..length]).ok()?;
    let path = text.strip_prefix('"')?.strip_suffix('"')?;
    // The root of a drive ends with two, see below.
    Some(path.strip_suffix(r"\\").map_or_else(|| path.into(), |root| format!(r"{root}\").into()))
}

/// One argument. A `\` before the last quote would make it part of the text, so it is doubled.
fn quoted(path: &str) -> String {
    let end = if path.ends_with('\\') { r"\" } else { "" };
    format!("\"{path}{end}\"")
}

/// Shows `progress` on the icon of every window of this app.
pub fn show_progress(progress: TaskbarProgress) -> std::result::Result<(), ShellError> {
    use_com();
    // SAFETY: the windows are only passed on, and Windows ignores one that has closed since.
    unsafe {
        let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        taskbar.HrInit()?;
        for window in own_windows() {
            let (state, part) = match progress {
                TaskbarProgress::None => (TBPF_NOPROGRESS, None),
                TaskbarProgress::Busy => (TBPF_INDETERMINATE, None),
                TaskbarProgress::Part(part) => (TBPF_NORMAL, Some(part)),
                TaskbarProgress::Waits(part) => (TBPF_PAUSED, Some(part)),
                TaskbarProgress::Problem => (TBPF_ERROR, Some(1000)),
            };
            taskbar.SetProgressState(window, state)?;
            if let Some(part) = part {
                taskbar.SetProgressValue(window, part.into(), 1000)?;
            }
        }
    }
    Ok(())
}

/// The windows of this process that have a place on the taskbar.
fn own_windows() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, windows: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: `windows` is the list below, which waits for this call to end.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut process));
            let is_owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
            if process == GetCurrentProcessId() && IsWindowVisible(window).as_bool() && !is_owned {
                (*(windows.0 as *mut Vec<HWND>)).push(window);
            }
        }
        true.into()
    }
    let mut windows = Vec::new();
    // SAFETY: `windows` outlives the call, which ends before this function does.
    // It fails only when a window closes meanwhile, and the ones found so far still count.
    let _ = unsafe { EnumWindows(Some(add), LPARAM((&raw mut windows) as isize)) };
    windows
}

#[cfg(test)]
#[path = "../../tests/unit/shell/taskbar.rs"]
mod tests;
