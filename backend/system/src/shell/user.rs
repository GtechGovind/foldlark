//! Who runs this program, so that only their own copies talk to each other.

use std::{fs::File, io, os::windows::io::AsRawHandle};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::ConvertSidToStringSidW, EqualSid, GetKernelObjectSecurity, GetLengthSid,
            GetSecurityDescriptorOwner, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
            TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER, TokenSessionId, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::{BOOL, PWSTR},
};

/// The user this program runs as.
pub(super) struct User {
    /// As 8-byte numbers, because Windows reads parts of it as larger numbers.
    pub(super) sid: Vec<u64>,
    pub(super) session: u32,
}

impl User {
    pub(super) fn current() -> io::Result<Self> {
        let mut token = HANDLE::default();
        // SAFETY: the token is closed once, after its last use. The id inside `user` points into `user`, which
        // is alive while it is copied, and the copy has room for the whole id.
        unsafe {
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let user = token_information(token, TokenUser);
            let session = token_information(token, TokenSessionId);
            CloseHandle(token)?;
            let user = user?;
            let id = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let bytes = GetLengthSid(id) as usize;
            let mut sid = vec![0_u64; bytes.div_ceil(8)];
            std::ptr::copy_nonoverlapping(id.0.cast::<u8>(), sid.as_mut_ptr().cast(), bytes);
            Ok(Self { sid, session: *session?.as_ptr().cast() })
        }
    }

    pub(super) fn id(&self) -> PSID {
        PSID(self.sid.as_ptr().cast_mut().cast())
    }

    /// Different for each user and each time they are signed in, because each has a desktop of their own.
    pub(super) fn pipe_name(&self, app: &str) -> String {
        let sid: String = self.sid.iter().map(|part| format!("{part:x}-")).collect();
        format!(r"\\.\pipe\{app}-{sid}{}", self.session)
    }

    pub(super) fn owns(&self, pipe: &File) -> io::Result<bool> {
        // SAFETY: both ids are whole and alive during the call.
        with_owner(pipe, |owner| unsafe { EqualSid(owner, self.id()).is_ok() })
    }
}

/// The user a pipe belongs to, as Windows writes an id, such as `S-1-5-21-1-2-3-1001`.
pub(super) fn owner_of(pipe: &File) -> io::Result<String> {
    with_owner(pipe, |owner| {
        let mut text = PWSTR::null();
        // SAFETY: Windows allocates the text. It is copied and then freed once.
        unsafe {
            ConvertSidToStringSidW(owner, &mut text)?;
            let copy = text.to_string().map_err(io::Error::other);
            LocalFree(Some(HLOCAL(text.0.cast())));
            copy
        }
    })?
}

fn with_owner<T>(pipe: &File, look: impl FnOnce(PSID) -> T) -> io::Result<T> {
    // More than an owner's id can need.
    let mut buffer = [0_u64; 64];
    let descriptor = PSECURITY_DESCRIPTOR(buffer.as_mut_ptr().cast());
    let (mut owner, mut by_default, mut needed) = (PSID::default(), BOOL(0), 0);
    // SAFETY: Windows writes at most the given size, and the owner points into `buffer`, which is still alive.
    unsafe {
        let size = size_of_val(&buffer) as u32;
        let what = OWNER_SECURITY_INFORMATION.0;
        GetKernelObjectSecurity(HANDLE(pipe.as_raw_handle()), what, Some(descriptor), size, &mut needed)?;
        GetSecurityDescriptorOwner(descriptor, &mut owner, &mut by_default)?;
    }
    if owner.is_invalid() { Err(io::ErrorKind::InvalidData.into()) } else { Ok(look(owner)) }
}

/// # Safety
/// `token` must be open.
unsafe fn token_information(token: HANDLE, what: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u64>> {
    // More than one user's id can need.
    let mut buffer = vec![0_u64; 32];
    let mut used = 0;
    // SAFETY: Windows writes at most the size we give, and the caller keeps the token open.
    unsafe { GetTokenInformation(token, what, Some(buffer.as_mut_ptr().cast()), 256, &mut used)? };
    Ok(buffer)
}
