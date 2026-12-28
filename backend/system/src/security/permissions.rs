//! Who can do what with a file or folder. Changing it is left to Windows' own window.

use std::path::Path;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Security::{
            ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, AccessCheck,
            Authorization::{ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT},
            DACL_SECURITY_INFORMATION, DuplicateToken, GENERIC_MAPPING, GROUP_SECURITY_INFORMATION, GetAce,
            INHERIT_ONLY_ACE, LookupAccountSidW, MapGenericMask, OWNER_SECURITY_INFORMATION, PRIVILEGE_SET,
            PSECURITY_DESCRIPTOR, PSID, SID_NAME_USE, SecurityIdentification, SidTypeUser, TOKEN_DUPLICATE,
            TOKEN_QUERY,
        },
        Storage::FileSystem::{
            DELETE, FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_READ_DATA,
            FILE_WRITE_DATA,
        },
        System::{
            SystemServices::{ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE, MAXIMUM_ALLOWED},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
    core::{BOOL, HSTRING, PWSTR, Result},
};

use crate::{folders::long_path, operations::OperationError};

/// What somebody can do, the least first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    #[default]
    Nothing,
    /// Only something small, such as seeing its name.
    Little,
    /// Put something in, but not look at it.
    Write,
    Read,
    /// Read, write and delete.
    Change,
    /// Also decide who can do what.
    Everything,
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Right {
    /// The account as Windows calls it, or its number when the account is gone.
    pub name: String,
    pub is_user: bool,
    /// The account no longer exists, or cannot be asked now.
    pub is_unknown: bool,
    pub can: Level,
    /// Forbidden goes before allowed.
    pub cannot: Level,
}

/// Who can do what with one item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Access {
    pub owner: Option<String>,
    /// What this user can do here, with everything counted.
    pub mine: Level,
    pub rights: Vec<Right>,
    /// Nobody set any limit.
    pub is_open_to_all: bool,
}

const RULES: GENERIC_MAPPING = GENERIC_MAPPING {
    GenericRead: FILE_GENERIC_READ.0,
    GenericWrite: FILE_GENERIC_WRITE.0,
    GenericExecute: FILE_GENERIC_EXECUTE.0,
    GenericAll: FILE_ALL_ACCESS.0,
};

/// Reads the rights. Nothing is changed.
pub fn access(path: &Path) -> std::result::Result<Access, OperationError> {
    let path = HSTRING::from(long_path(path).map_err(|_| OperationError::BadName)?.as_path());
    let parts = OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let (mut owner, mut list) = (PSID::default(), std::ptr::null_mut::<ACL>());
    let mut all = Block(PSECURITY_DESCRIPTOR::default());
    // SAFETY: Windows fills the three with pointers into one block, which `all` frees at the end.
    let read = unsafe {
        GetNamedSecurityInfoW(&path, SE_FILE_OBJECT, parts, Some(&mut owner), None, Some(&mut list), None, &mut all.0)
    };
    read.ok()?;
    // SAFETY: `owner` and `list` point into `all`, which is alive until the end of this function.
    unsafe {
        let owner = (!owner.is_invalid()).then(|| account(owner).0);
        let rights = if list.is_null() { Vec::new() } else { rights(list) };
        Ok(Access { owner, mine: mine(all.0).unwrap_or_default(), rights, is_open_to_all: list.is_null() })
    }
}

struct Block(PSECURITY_DESCRIPTOR);

impl Drop for Block {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Windows gave us this block, and it is freed once.
            unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
        }
    }
}

/// One line for each account, although Windows often keeps several.
///
/// # Safety
///
/// `list` must be a valid list that Windows gave.
unsafe fn rights(list: *const ACL) -> Vec<Right> {
    let mut lines: Vec<(String, Right, u32, u32)> = Vec::new();
    // SAFETY: the count is from the list itself, and both kinds of entries read here have the same layout.
    unsafe {
        for at in 0..u32::from((*list).AceCount) {
            let mut entry = std::ptr::null_mut();
            if GetAce(list, at, &mut entry).is_err() {
                continue;
            }
            let head = &*entry.cast::<ACE_HEADER>();
            let kind = u32::from(head.AceType);
            // This one is only for what will be made inside.
            let is_for_inside = u32::from(head.AceFlags) & INHERIT_ONLY_ACE.0 != 0;
            if is_for_inside || !matches!(kind, ACCESS_ALLOWED_ACE_TYPE | ACCESS_DENIED_ACE_TYPE) {
                continue;
            }
            let entry = entry.cast::<ACCESS_ALLOWED_ACE>();
            let mut mask = (*entry).Mask;
            MapGenericMask(&mut mask, &RULES);
            let person = PSID((&raw mut (*entry).SidStart).cast());
            let number = number(person);
            let line = match lines.iter().position(|(known, ..)| *known == number) {
                Some(at) => at,
                None => {
                    let (name, is_user, is_unknown) = account(person);
                    let right = Right { name, is_user, is_unknown, can: Level::Nothing, cannot: Level::Nothing };
                    lines.push((number, right, 0, 0));
                    lines.len() - 1
                }
            };
            let (_, _, allowed, forbidden) = &mut lines[line];
            *(if kind == ACCESS_ALLOWED_ACE_TYPE { allowed } else { forbidden }) |= mask;
        }
    }
    let finish = |(_, right, allowed, forbidden): (String, Right, u32, u32)| Right {
        can: level(allowed & !forbidden),
        cannot: level(forbidden),
        ..right
    };
    lines.into_iter().map(finish).collect()
}

fn level(mask: u32) -> Level {
    let has = |wanted: u32| mask & wanted == wanted;
    match () {
        () if has(FILE_ALL_ACCESS.0) => Level::Everything,
        () if has(FILE_READ_DATA.0 | FILE_WRITE_DATA.0 | DELETE.0) => Level::Change,
        () if has(FILE_READ_DATA.0) => Level::Read,
        () if has(FILE_WRITE_DATA.0) => Level::Write,
        () if mask != 0 => Level::Little,
        () => Level::Nothing,
    }
}

/// What the user of this program can do, as Windows itself decides it.
///
/// # Safety
///
/// `rules` must be a valid block that Windows gave, with owner, group and list.
unsafe fn mine(rules: PSECURITY_DESCRIPTOR) -> Result<Level> {
    let (mut own, mut copy) = (HANDLE::default(), HANDLE::default());
    let (mut can, mut is_allowed) = (0, BOOL(0));
    let mut used = PRIVILEGE_SET::default();
    let mut size = size_of::<PRIVILEGE_SET>() as u32;
    // SAFETY: both tokens are closed once, and everything Windows writes to outlives the calls.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_DUPLICATE | TOKEN_QUERY, &mut own)?;
        let copied = DuplicateToken(own, SecurityIdentification, &mut copy);
        let _ = CloseHandle(own);
        copied?;
        let checked =
            AccessCheck(rules, copy, MAXIMUM_ALLOWED, &RULES, Some(&mut used), &mut size, &mut can, &mut is_allowed);
        let _ = CloseHandle(copy);
        checked?;
    }
    Ok(if is_allowed.as_bool() { level(can) } else { Level::Nothing })
}

/// Its name, whether it is one person, and whether nobody knows it.
///
/// # Safety
///
/// `person` must point to a valid account number.
unsafe fn account(person: PSID) -> (String, bool, bool) {
    let (mut name, mut place) = ([0_u16; 257], [0_u16; 257]);
    let (mut length, mut place_length) = (name.len() as u32, place.len() as u32);
    let mut kind = SID_NAME_USE::default();
    // SAFETY: Windows writes at most the lengths we give, and sets them to what it wrote.
    let found = unsafe {
        LookupAccountSidW(
            None,
            person,
            Some(PWSTR(name.as_mut_ptr())),
            &mut length,
            Some(PWSTR(place.as_mut_ptr())),
            &mut place_length,
            &mut kind,
        )
    };
    match found {
        Ok(()) => (String::from_utf16_lossy(&name[..length as usize]), kind == SidTypeUser, false),
        // SAFETY: as the caller promised.
        Err(_) => (unsafe { number(person) }, false, true),
    }
}

/// Such as `S-1-5-18`.
///
/// # Safety
///
/// `person` must point to a valid account number.
unsafe fn number(person: PSID) -> String {
    let mut text = PWSTR::null();
    // SAFETY: Windows makes the text, which is freed here once.
    unsafe {
        if ConvertSidToStringSidW(person, &mut text).is_err() {
            return String::new();
        }
        let number = text.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(text.0.cast())));
        number
    }
}

#[cfg(test)]
#[path = "../../tests/unit/security/permissions.rs"]
mod tests;
