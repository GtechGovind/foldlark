//! The owner of a file or folder and who may use it, as one line of text in the form that Windows itself uses.

use std::io;

use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertSecurityDescriptorToStringSecurityDescriptorW,
                ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            DACL_SECURITY_INFORMATION, GetKernelObjectSecurity, OBJECT_SECURITY_INFORMATION,
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SetKernelObjectSecurity,
        },
    },
    core::{HSTRING, PWSTR},
};

use crate::folders::Held;

/// The parts that are read and written. The rest needs other rights and is never changed.
const PARTS: OBJECT_SECURITY_INFORMATION =
    OBJECT_SECURITY_INFORMATION(OWNER_SECURITY_INFORMATION.0 | DACL_SECURITY_INFORMATION.0);
/// The part of Windows that installs and protects Windows' own files.
const INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

/// Memory that Windows gave us.
struct FromWindows(HLOCAL);

impl Drop for FromWindows {
    fn drop(&mut self) {
        // SAFETY: Windows allocated it for us, and it is freed once.
        unsafe { LocalFree(Some(self.0)) };
    }
}

/// The owner and the rights of an item, such as `O:BAD:AI(A;ID;FA;;;SY)`. Needs [`crate::folders::For::Rights`].
///
/// Exactly as they are on the drive. The other ways of Windows to ask guess what came from the folder above when old
/// rights do not say so, and guess again when that folder has changed.
pub fn rights(item: &Held) -> io::Result<String> {
    let mut size = 0;
    // SAFETY: the item is open. It only tells the size, and writes nothing without room.
    let _ = unsafe { GetKernelObjectSecurity(item.handle(), PARTS.0, None, 0, &raw mut size) };
    // Numbers of eight bytes, because Windows wants it to begin at such a place.
    let mut room = vec![0_u64; (size as usize).div_ceil(8)];
    let found = PSECURITY_DESCRIPTOR(room.as_mut_ptr().cast());
    let mut text = PWSTR::null();
    // SAFETY: `room` has the size that Windows asked for, and Windows allocates the text, which ends with a zero and is
    // freed below.
    unsafe {
        GetKernelObjectSecurity(item.handle(), PARTS.0, Some(found), size, &raw mut size)?;
        ConvertSecurityDescriptorToStringSecurityDescriptorW(found, SDDL_REVISION_1, PARTS, &mut text, None)?;
        let _text = FromWindows(HLOCAL(text.0.cast()));
        text.to_string().map_err(io::Error::other)
    }
}

/// Gives this one item the owner and the rights in `text`. Nothing else changes, also not what is in a folder.
pub fn set_rights(item: &Held, text: &str) -> io::Result<()> {
    let mut made = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the text outlives the call, and Windows allocates the answer, which is freed below.
    unsafe {
        let text = HSTRING::from(keeping_marks(text));
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&text, SDDL_REVISION_1, &mut made, None)?;
    }
    let _made = FromWindows(HLOCAL(made.0));
    // SAFETY: the item is open and `made` is alive.
    Ok(unsafe { SetKernelObjectSecurity(item.handle(), PARTS, made) }?)
}

/// `text` with `user` as the owner, who may do everything from now on. All other rights stay.
/// `None` when the text is not from [`rights`].
pub fn given_to(text: &str, user: &str, is_folder: bool) -> Option<String> {
    let (_, list) = text.split_once("D:")?;
    let begin = list.find('(').unwrap_or(list.len());
    let (marks, entries) = list.split_at(begin);
    if marks.contains("NO_ACCESS_CONTROL") {
        // Everybody may do everything already.
        return Some(format!("O:{user}D:{list}"));
    }
    // New items in the folder get it too.
    let below = if is_folder { "OICI" } else { "" };
    Some(format!("O:{user}D:{marks}(A;{below};FA;;;{user}){entries}"))
}

/// Whether the item is one of Windows' own, wherever it lies.
pub fn belongs_to_installer(text: &str) -> bool {
    text.strip_prefix("O:").is_some_and(|owner| owner.starts_with(INSTALLER))
}

/// Without a second mark, Windows would forget that rights came from the folder above.
fn keeping_marks(text: &str) -> String {
    match text.split_once("D:") {
        Some((owner, list)) => {
            let begin = list.find('(').unwrap_or(list.len());
            let (marks, entries) = list.split_at(begin);
            let more = if marks.contains("AI") && !marks.contains("AR") { "AR" } else { "" };
            format!("{owner}D:{marks}{more}{entries}")
        }
        None => text.into(),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/security/rights.rs"]
mod tests;
