//! PowerShell inside a pseudo console: what it draws and what is typed go through two pipes.
//!
//! No folder name is part of the command, so a name can never run anything.

use std::{
    env,
    ffi::c_void,
    fs::File,
    mem::size_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    ptr::null_mut,
};

use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{
            Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole},
            Pipes::CreatePipe,
            Threading::{
                CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT,
                InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
                PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use super::{ShellError, terminal::powershell};
use crate::operations::shell_path;

/// Lets go of the folder that PowerShell was started in, so that it can still be renamed and deleted, and says
/// in the output when it waits for a command.
const START: &str = "try{[Environment]::CurrentDirectory=$env:SystemRoot}catch{};\
    $global:UndofoldPrompt=$function:prompt;\
    function global:prompt{\\\"$([char]27)]133;A$([char]7)\\\"+(& $global:UndofoldPrompt)};";
/// Lines that begin with a space are our own, so they stay out of the user's history. The rest is as they set it.
const OWN_LINES: &str = "try{$global:UndofoldHistory=(Get-PSReadLineOption).AddToHistoryHandler;\
    Set-PSReadLineOption -AddToHistoryHandler{param($line)if($line.StartsWith(' ')){$false}\
    elseif($global:UndofoldHistory){$global:UndofoldHistory.Invoke($line)}else{$true}}}catch{};";
const NO_HISTORY: &str = "try{Set-PSReadLineOption -HistorySaveStyle SaveNothing}catch{};";

/// Whether PowerShell writes the commands down for the next time, as it does in a window of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum History {
    Kept,
    /// For an app that must leave nothing on this PC.
    NotKept,
}

/// A running PowerShell. Dropping it ends PowerShell and what runs in it, which can take a moment.
pub struct Console {
    screen: HPCON,
    process: OwnedHandle,
}

// SAFETY: Windows allows the handle of a pseudo console to be used from any thread.
unsafe impl Send for Console {}
// SAFETY: Resizing is the only call through a shared reference, and Windows takes one after the other.
unsafe impl Sync for Console {}

/// The ends of the two pipes that belong to us.
pub struct Pipes {
    /// What the console draws, as text with escape codes. It ends after the [`Console`] was dropped.
    pub output: File,
    pub input: File,
}

impl Console {
    /// Starts PowerShell in `folder`, with room for `columns` and `rows`.
    pub fn open(folder: &Path, columns: u16, rows: u16, history: History) -> Result<(Self, Pipes), ShellError> {
        if !folder.metadata()?.is_dir() {
            return Err(ShellError::NotFound);
        }
        let folder = HSTRING::from(shell_path(folder)?.as_path());
        let (their_input, input) = pipe()?;
        let (output, their_output) = pipe()?;
        // SAFETY: Both handles are open, and Windows makes copies of its own.
        let screen =
            unsafe { CreatePseudoConsole(size(columns, rows), handle(&their_input), handle(&their_output), 0) }?;
        let process = match start(&screen, &folder, history) {
            Ok(process) => process,
            Err(error) => {
                // Otherwise closing would wait for somebody who reads.
                drop((output, their_output));
                // SAFETY: It was made above and is not used after this.
                unsafe { ClosePseudoConsole(screen) };
                return Err(error);
            }
        };
        Ok((Self { screen, process }, Pipes { output: output.into(), input: input.into() }))
    }

    pub fn resize(&self, columns: u16, rows: u16) -> Result<(), ShellError> {
        // SAFETY: The console is open as long as `self`.
        Ok(unsafe { ResizePseudoConsole(self.screen, size(columns, rows)) }?)
    }

    /// Is set when PowerShell has ended, to wait for it.
    pub fn ended(&self) -> HANDLE {
        handle(&self.process)
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: Nobody can use it after this.
        unsafe { ClosePseudoConsole(self.screen) };
    }
}

fn start(screen: &HPCON, folder: &HSTRING, history: History) -> Result<OwnedHandle, ShellError> {
    let program = HSTRING::from(best_powershell()?.as_path());
    let history = if history == History::NotKept { NO_HISTORY } else { "" };
    let mut command: Vec<u16> = format!("powershell -NoLogo -NoExit -Command \"{START}{OWN_LINES}{history}\"")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut bytes = 0;
    // SAFETY: Without a list, this only tells the size and always reports an error.
    let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut bytes) };
    // Of this type, so that the list starts at an address that Windows accepts.
    let mut space = vec![0_usize; bytes.div_ceil(size_of::<usize>())];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(space.as_mut_ptr().cast());
    // SAFETY: `space` is as large as Windows asked for, and lives until after the list is deleted.
    unsafe { InitializeProcThreadAttributeList(Some(list), 1, None, &mut bytes) }?;
    let mut info = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
    info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    // With empty handles, so that it uses the console and not what our own program was started with.
    info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    let mut made = PROCESS_INFORMATION::default();
    // SAFETY: For this attribute Windows wants the handle itself as the value. All texts end with a zero and
    // outlive the calls, and `command` may be changed by Windows.
    let result = unsafe {
        let value = Some(screen.0 as *const c_void);
        UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            value,
            size_of::<HPCON>(),
            None,
            None,
        )
        .and_then(|()| {
            CreateProcessW(
                &program,
                Some(PWSTR(command.as_mut_ptr())),
                None,
                None,
                false,
                EXTENDED_STARTUPINFO_PRESENT,
                None,
                PCWSTR(folder.as_ptr()),
                &info.StartupInfo,
                &mut made,
            )
        })
    };
    // SAFETY: The list was made above and is not used after this.
    unsafe { DeleteProcThreadAttributeList(list) };
    result?;
    // SAFETY: Windows gave us both handles, and nobody else closes them.
    let (process, _thread) =
        unsafe { (OwnedHandle::from_raw_handle(made.hProcess.0), OwnedHandle::from_raw_handle(made.hThread.0)) };
    Ok(process)
}

/// The end to read from and the end to write to.
fn pipe() -> Result<(OwnedHandle, OwnedHandle), ShellError> {
    let (mut read, mut write) = (HANDLE(null_mut()), HANDLE(null_mut()));
    // SAFETY: Both places can be written to. After that both handles are ours alone.
    unsafe {
        CreatePipe(&mut read, &mut write, None, 0)?;
        Ok((OwnedHandle::from_raw_handle(read.0), OwnedHandle::from_raw_handle(write.0)))
    }
}

/// PowerShell 7 when it is installed, and else the one of Windows. Full paths, so that no other can take its place.
fn best_powershell() -> Result<PathBuf, ShellError> {
    let newer = env::var_os("ProgramFiles").map(|folder| PathBuf::from(folder).join(r"PowerShell\7\pwsh.exe"));
    newer.filter(|program| program.is_file()).map_or_else(powershell, Ok)
}

fn handle(of: &impl AsRawHandle) -> HANDLE {
    HANDLE(of.as_raw_handle())
}

/// Windows counts with a sign, and wants at least one of each.
fn size(columns: u16, rows: u16) -> COORD {
    let fit = |count: u16| i16::try_from(count.max(1)).unwrap_or(i16::MAX);
    COORD { X: fit(columns), Y: fit(rows) }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/console.rs"]
mod tests;
