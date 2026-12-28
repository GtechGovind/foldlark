//! Passwords in Windows' own store, which encrypts them for this user of this PC.

use std::slice;

use windows::{
    Win32::{
        Foundation::{ERROR_NOT_FOUND, FILETIME},
        Security::Credentials::{
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_PERSIST_SESSION, CRED_TYPE_GENERIC,
            CREDENTIALW, CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW,
        },
    },
    core::{HSTRING, PWSTR, Result},
};

/// Saves `secret` as the entry `name`, in place of an older one. Without `is_kept` Windows forgets it when the user
/// signs out.
pub fn save(name: &str, secret: &str, is_kept: bool) -> Result<()> {
    let (mut target, mut blob) = (HSTRING::from(name).to_vec(), secret.as_bytes().to_vec());
    target.push(0);
    if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(windows::Win32::Foundation::ERROR_INVALID_PARAMETER.into());
    }
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        LastWritten: FILETIME::default(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: if is_kept { CRED_PERSIST_LOCAL_MACHINE } else { CRED_PERSIST_SESSION },
        ..Default::default()
    };
    // SAFETY: both buffers live through the call, the name ends with a zero, and the size is that of the buffer.
    let saved = unsafe { CredWriteW(&entry, 0) };
    clear(&mut blob);
    saved
}

/// `None` when there is no such entry.
pub fn read(name: &str) -> Result<Option<String>> {
    let mut entry = std::ptr::null_mut();
    // SAFETY: the name lives through the call. On success Windows gives one entry, which is freed below and whose
    // buffer has the size it says.
    unsafe {
        match CredReadW(&HSTRING::from(name), CRED_TYPE_GENERIC, None, &mut entry) {
            Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => return Ok(None),
            other => other?,
        }
        let (blob, size) = ((*entry).CredentialBlob, (*entry).CredentialBlobSize as usize);
        let bytes: &mut [u8] = if size == 0 { &mut [] } else { slice::from_raw_parts_mut(blob, size) };
        let secret = String::from_utf8_lossy(bytes).into_owned();
        clear(bytes);
        CredFree(entry.cast());
        Ok(Some(secret))
    }
}

/// Removes the entry. One that is not there is fine.
pub fn forget(name: &str) -> Result<()> {
    // SAFETY: the name lives through the call.
    match unsafe { CredDeleteW(&HSTRING::from(name), CRED_TYPE_GENERIC, None) } {
        Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        other => other,
    }
}

/// Removes every entry whose name starts with `start`.
pub fn forget_all(start: &str) -> Result<()> {
    let (mut count, mut entries) = (0, std::ptr::null_mut());
    // SAFETY: the filter lives through the call. On success Windows gives `count` entries with a name each, which are
    // freed after the names were read.
    let names: Vec<String> = unsafe {
        match CredEnumerateW(&HSTRING::from(format!("{start}*")), None, &mut count, &mut entries) {
            Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => return Ok(()),
            other => other?,
        }
        let all = slice::from_raw_parts(entries, count as usize);
        let names = all.iter().filter_map(|entry| (**entry).TargetName.to_string().ok()).collect();
        CredFree(entries.cast());
        names
    };
    names.iter().filter(|name| name.starts_with(start)).try_for_each(|name| forget(name))
}

/// So that the secret does not stay behind in memory that is used again.
fn clear(bytes: &mut [u8]) {
    bytes.fill(0);
    std::hint::black_box(bytes);
}

#[cfg(test)]
#[path = "../../tests/unit/security/secrets.rs"]
mod tests;
