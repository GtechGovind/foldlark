//! Who runs this program, so that only their own copies talk to each other.

use std::{fs::File, io, os::windows::io::AsRawHandle};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{
            EqualSid, GetKernelObjectSecurity, GetLengthSid, GetSecurityDescriptorOwner, GetTokenInformation,
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER,
            TokenSessionId, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::BOOL,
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
        // More than an owner's id can need.
        let mut buffer = [0_u64; 64];
        let descriptor = PSECURITY_DESCRIPTOR(buffer.as_mut_ptr().cast());
        let (mut owner, mut by_default, mut needed) = (PSID::default(), BOOL(0), 0);
        // SAFETY: Windows writes at most the given size, and the owner points into `buffer`, which is still alive.
        unsafe {
            let size = size_of_val(&buffer) as u32;
            GetKernelObjectSecurity(
                HANDLE(pipe.as_raw_handle()),
                OWNER_SECURITY_INFORMATION.0,
                Some(descriptor),
                size,
                &mut needed,
            )?;
            GetSecurityDescriptorOwner(descriptor, &mut owner, &mut by_default)?;
            Ok(!owner.is_invalid() && EqualSid(owner, self.id()).is_ok())
        }
    }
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
