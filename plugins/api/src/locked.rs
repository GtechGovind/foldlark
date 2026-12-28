//! Starts a program that opens risky files, so that a bad file can do no harm.
//!
//! It runs in an AppContainer without any rights: no network, no files but the ones we hand over, and nothing of
//! ours that is not meant for every app. A job limits its memory, and it cannot start programs.

use std::{
    ffi::{OsStr, OsString, c_void},
    fs::File,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
};

use windows::{
    Win32::{
        Foundation::{HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, NTSTATUS, SetHandleInformation},
        Security::{
            FreeSid, Isolation::DeriveAppContainerSidFromAppContainerName, PSID, SID_AND_ATTRIBUTES, TOKEN_ACCESS_MASK,
            TOKEN_ALL_ACCESS,
        },
        System::{
            IO::{CreateIoCompletionPort, GetQueuedCompletionStatus},
            JobObjects::{
                CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_UILIMIT_DESKTOP,
                JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS, JOB_OBJECT_UILIMIT_HANDLES,
                JOB_OBJECT_UILIMIT_READCLIPBOARD, JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS,
                JOB_OBJECT_UILIMIT_WRITECLIPBOARD, JOBOBJECT_ASSOCIATE_COMPLETION_PORT,
                JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOBOBJECTINFOCLASS,
                JobObjectAssociateCompletionPortInformation, JobObjectBasicUIRestrictions,
                JobObjectExtendedLimitInformation, SetInformationJobObject,
            },
            Pipes::CreatePipe,
            SystemServices::{JOB_OBJECT_MSG_JOB_MEMORY_LIMIT, JOB_OBJECT_MSG_PROCESS_MEMORY_LIMIT},
            Threading::{
                CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, DETACHED_PROCESS, DeleteProcThreadAttributeList,
                EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, InitializeProcThreadAttributeList,
                LPPROC_THREAD_ATTRIBUTE_LIST, OpenProcessToken, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
                UpdateProcThreadAttribute,
            },
            WindowsProgramming::PROCESS_CREATION_CHILD_PROCESS_RESTRICTED,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

/// Fails every call for windows and drawing. The largest part of the kernel, and the one attacked most.
const NO_WINDOWS: u64 = 1 << 28;

/// How a program is shut in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock {
    /// Two programs with different names cannot reach each other. At most 64 letters, digits, `.` and `-`.
    pub name: String,
    /// The most memory, in bytes.
    pub memory: usize,
    /// Whether it needs the parts of Windows for windows and drawing. One that only calculates does not.
    pub draws: bool,
}

/// A running program and the ways to it.
pub struct Started {
    pub process: OwnedHandle,
    pub job: Job,
    pub input: File,
    pub output: File,
}

/// Windows ends the program when this is closed.
pub struct Job {
    _job: OwnedHandle,
    /// Where Windows says that the program wanted too much memory.
    news: OwnedHandle,
}

impl Job {
    fn new(memory: usize) -> io::Result<Self> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION { ProcessMemoryLimit: memory, ..Default::default() };
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_PROCESS_MEMORY
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            // No window of Windows that says a program has crashed.
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        let screen = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: JOB_OBJECT_UILIMIT_DESKTOP
                | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
                | JOB_OBJECT_UILIMIT_EXITWINDOWS
                | JOB_OBJECT_UILIMIT_HANDLES
                | JOB_OBJECT_UILIMIT_READCLIPBOARD
                | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                | JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
        };
        // SAFETY: the new handles have no other owner.
        let (job, news) = unsafe {
            let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0);
            (job, OwnedHandle::from_raw_handle(CreateIoCompletionPort(INVALID_HANDLE_VALUE, None, 0, 1)?.0))
        };
        let port = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
            CompletionKey: std::ptr::null_mut(),
            CompletionPort: HANDLE(news.as_raw_handle()),
        };
        limit(&job, JobObjectExtendedLimitInformation, &limits)?;
        limit(&job, JobObjectBasicUIRestrictions, &screen)?;
        limit(&job, JobObjectAssociateCompletionPortInformation, &port)?;
        Ok(Self { _job: job, news })
    }

    /// Whether the program was refused memory since the last call.
    pub fn wanted_too_much(&self) -> bool {
        let (mut message, mut key, mut detail) = (0, 0, std::ptr::null_mut());
        let mut found = false;
        // SAFETY: the port is open and the pointers are to locals. `detail` is a number here and never followed.
        while unsafe {
            GetQueuedCompletionStatus(HANDLE(self.news.as_raw_handle()), &mut message, &mut key, &mut detail, 0)
        }
        .is_ok()
        {
            found |= matches!(message, JOB_OBJECT_MSG_PROCESS_MEMORY_LIMIT | JOB_OBJECT_MSG_JOB_MEMORY_LIMIT);
        }
        found
    }
}

fn limit<T>(job: &OwnedHandle, kind: JOBOBJECTINFOCLASS, limit: &T) -> io::Result<()> {
    // SAFETY: `kind` belongs to the type of `limit`, which outlives the call and has the size we say.
    unsafe {
        let size = size_of::<T>() as u32;
        SetInformationJobObject(HANDLE(job.as_raw_handle()), kind, std::ptr::from_ref(limit).cast(), size)?;
    }
    Ok(())
}

/// Starts `program` shut in.
pub fn start(program: &Path, arguments: &[OsString], lock: &Lock) -> io::Result<Started> {
    let job = Job::new(lock.memory)?;
    let (read_input, input) = pipe()?;
    let (output, write_output) = pipe()?;
    let theirs = [HANDLE(read_input.as_raw_handle()), HANDLE(write_output.as_raw_handle())];
    let nobody = nobody(&lock.name)?;
    let jobs = [HANDLE(job._job.as_raw_handle())];
    let no_programs = PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;
    let mut attributes = Attributes::new(4)?;
    // SAFETY: each value is of the type that belongs to its number and lives until the program has started.
    unsafe {
        attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &theirs)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
        attributes.set(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &no_programs)?;
        if !lock.draws {
            attributes.set(PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, &NO_WINDOWS)?;
        }
    }
    let mut how = STARTUPINFOEXW { lpAttributeList: attributes.list(), ..Default::default() };
    how.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    how.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    (how.StartupInfo.hStdInput, how.StartupInfo.hStdOutput) = (theirs[0], theirs[1]);
    let name = wide(program.as_os_str());
    let mut line = command_line(program, arguments);
    let environment = environment();
    let folder = wide(&std::env::var_os("SystemRoot").unwrap_or_default());
    let mut started = PROCESS_INFORMATION::default();
    for handle in theirs {
        // SAFETY: the handle is ours and open. Only the program in the list above gets it.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)? };
    }
    // SAFETY: all texts end with a zero, `line` can be written to, and everything outlives the call. The two new
    // handles have no other owner.
    let process = unsafe {
        CreateProcessAsUserW(
            Some(HANDLE(nobody.as_raw_handle())),
            PCWSTR(name.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            // Not even a console, because that would be a program of its own.
            DETACHED_PROCESS | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            Some(environment.as_ptr().cast()),
            PCWSTR(folder.as_ptr()),
            &how.StartupInfo,
            &mut started,
        )?;
        drop(OwnedHandle::from_raw_handle(started.hThread.0));
        OwnedHandle::from_raw_handle(started.hProcess.0)
    };
    Ok(Started { process, job, input: input.into(), output: output.into() })
}

/// The end to read from and the end to write to.
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    // SAFETY: the pointers are to locals, and the new handles have no other owner.
    unsafe {
        CreatePipe(&mut read, &mut write, None, 0)?;
        Ok((OwnedHandle::from_raw_handle(read.0), OwnedHandle::from_raw_handle(write.0)))
    }
}

// The documented way needs a profile, which leaves an entry in the registry and a folder on the PC for good.
// Browsers make their locked processes with this function too.
#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtCreateLowBoxToken(
        token: *mut HANDLE,
        existing: HANDLE,
        access: TOKEN_ACCESS_MASK,
        attributes: *const c_void,
        container: PSID,
        right_count: u32,
        rights: *const SID_AND_ATTRIBUTES,
        handle_count: u32,
        handles: *const HANDLE,
    ) -> NTSTATUS;
}

/// The user, but in the AppContainer `name` without any rights.
fn nobody(name: &str) -> io::Result<OwnedHandle> {
    let (mut own, mut nobody) = (HANDLE::default(), HANDLE::default());
    // SAFETY: the pointers are to locals, the lists are empty, the name is made and freed once, and the new
    // handles have no other owner.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own)?;
        let own_closes = OwnedHandle::from_raw_handle(own.0);
        let own = HANDLE(own_closes.as_raw_handle());
        let name = DeriveAppContainerSidFromAppContainerName(&HSTRING::from(name))?;
        let (nothing, no_rights, no_handles) = (std::ptr::null(), std::ptr::null(), std::ptr::null());
        let made = NtCreateLowBoxToken(&mut nobody, own, TOKEN_ALL_ACCESS, nothing, name, 0, no_rights, 0, no_handles);
        FreeSid(name);
        made.ok()?;
        Ok(OwnedHandle::from_raw_handle(nobody.0))
    }
}

/// What Windows must know before a program starts.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0;
        // SAFETY: without a list it only writes the size, which it calls an error.
        let _ = unsafe { InitializeProcThreadAttributeList(None, count, None, &mut size) };
        // Numbers and not bytes, because Windows keeps pointers in it.
        let mut list = Self(vec![0; size.div_ceil(size_of::<usize>())]);
        // SAFETY: the list has the size that Windows asked for.
        unsafe { InitializeProcThreadAttributeList(Some(list.list()), count, None, &mut size)? };
        Ok(list)
    }

    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr().cast::<c_void>())
    }

    /// # Safety
    /// `value` must have the type that belongs to `kind`, and must live as long as this list is used.
    unsafe fn set<T>(&mut self, kind: u32, value: &T) -> io::Result<()> {
        let list = self.list();
        // SAFETY: the list is ready, and the caller promises the rest.
        unsafe {
            UpdateProcThreadAttribute(
                list,
                0,
                kind as usize,
                Some(std::ptr::from_ref(value).cast()),
                size_of::<T>(),
                None,
                None,
            )?;
        }
        Ok(())
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: `new` made the list ready.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

/// Only what Windows itself needs. The rest names the user and their folders.
fn environment() -> Vec<u16> {
    let mut all = Vec::new();
    for name in ["SystemDrive", "SystemRoot", "windir"] {
        if let Some(value) = std::env::var_os(name) {
            all.extend(name.encode_utf16().chain([u16::from(b'=')]).chain(wide(&value)));
        }
    }
    all.push(0);
    all
}

/// The program and what it is told, as Windows wants it. A quote cannot be part of a path.
fn command_line(program: &Path, arguments: &[OsString]) -> Vec<u16> {
    let mut line = OsString::new();
    for part in [program.as_os_str()].into_iter().chain(arguments.iter().map(OsString::as_os_str)) {
        line.push("\"");
        line.push(part);
        line.push("\" ");
    }
    wide(&line)
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}
