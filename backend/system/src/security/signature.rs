//! Who signed a program, and whether the signature is still right.
//!
//! Windows' own files are often signed in a list beside them, a catalog, so both ways are asked. Nothing is
//! looked up on the internet.

use std::{
    fs::File,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
};

use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, TRUST_E_NOSIGNATURE, TRUST_E_PROVIDER_UNKNOWN, TRUST_E_SUBJECT_FORM_UNKNOWN},
        Security::{
            Cryptography::{
                CERT_NAME_SIMPLE_DISPLAY_TYPE,
                Catalog::{
                    CATALOG_INFO, CryptCATAdminAcquireContext2, CryptCATAdminCalcHashFromFileHandle2,
                    CryptCATAdminEnumCatalogFromHash, CryptCATAdminReleaseCatalogContext, CryptCATAdminReleaseContext,
                    CryptCATCatalogInfoFromContext,
                },
                CertGetNameStringW,
            },
            WinTrust::{
                WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_CATALOG_INFO, WINTRUST_DATA, WINTRUST_DATA_0,
                WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_CATALOG, WTD_CHOICE_FILE,
                WTD_REVOCATION_CHECK_NONE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
                WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData,
                WinVerifyTrust,
            },
        },
        Storage::FileSystem::FILE_SHARE_READ,
    },
    core::{HRESULT, HSTRING, PCWSTR, w},
};

use crate::folders::{is_only_in_cloud, long_path};

/// What a signature says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signature {
    None,
    /// The file is exactly as `signer` made it.
    Valid {
        signer: String,
    },
    /// The file was changed since, or Windows does not trust the signer.
    NotValid {
        signer: Option<String>,
    },
}

/// Reads the signature of a program. `None` when the file cannot be read, or is only in the cloud.
pub fn signature(path: &Path) -> Option<Signature> {
    let path = long_path(path).ok()?;
    // Nobody may change it while it is checked.
    let file = File::options().read(true).share_mode(FILE_SHARE_READ.0).open(&path).ok()?;
    if is_only_in_cloud(file.metadata().ok()?.file_attributes()) {
        return None;
    }
    let (name, handle) = (HSTRING::from(path.as_path()), HANDLE(file.as_raw_handle()));
    let mut own = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(name.as_ptr()),
        hFile: handle,
        ..Default::default()
    };
    let own = WINTRUST_DATA {
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut own },
        ..Default::default()
    };
    Some(match verify(own) {
        Signature::None => in_catalog(&name, handle).unwrap_or(Signature::None),
        found => found,
    })
}

/// Looks for the file in the signed lists of Windows.
fn in_catalog(name: &HSTRING, file: HANDLE) -> Option<Signature> {
    let mut lists = 0;
    // SAFETY: `lists` is valid for the call, and is closed below exactly once.
    unsafe { CryptCATAdminAcquireContext2(&mut lists, None, w!("SHA256"), None, None) }.ok()?;
    let found = find_in(lists, name, file);
    // SAFETY: opened above.
    let _ = unsafe { CryptCATAdminReleaseContext(lists, 0) };
    found
}

fn find_in(lists: isize, name: &HSTRING, file: HANDLE) -> Option<Signature> {
    let (mut hash, mut length) = ([0_u8; 64], 64);
    // SAFETY: Windows writes at most `length` bytes to `hash`, and sets the real length.
    unsafe { CryptCATAdminCalcHashFromFileHandle2(lists, file, &mut length, Some(hash.as_mut_ptr()), None) }.ok()?;
    let hash = hash.get_mut(..length as usize)?;
    // SAFETY: `lists` is open. Zero means that no list has the file.
    let list = unsafe { CryptCATAdminEnumCatalogFromHash(lists, hash, None, None) };
    if list == 0 {
        return None;
    }
    let mut about = CATALOG_INFO { cbStruct: size_of::<CATALOG_INFO>() as u32, ..Default::default() };
    // SAFETY: `list` is open and is closed right after, once. `about` has its size set.
    let named = unsafe {
        let named = CryptCATCatalogInfoFromContext(list, &mut about, 0);
        let _ = CryptCATAdminReleaseCatalogContext(lists, list, 0);
        named
    };
    named.ok()?;
    // In the list the file has the name of its hash.
    let tag: HSTRING = hash.iter().map(|byte| format!("{byte:02X}")).collect::<String>().into();
    let mut member = WINTRUST_CATALOG_INFO {
        cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32,
        pcwszCatalogFilePath: PCWSTR(about.wszCatalogFile.as_ptr()),
        pcwszMemberTag: PCWSTR(tag.as_ptr()),
        pcwszMemberFilePath: PCWSTR(name.as_ptr()),
        hMemberFile: file,
        pbCalculatedFileHash: hash.as_mut_ptr(),
        cbCalculatedFileHash: length,
        hCatAdmin: lists,
        ..Default::default()
    };
    Some(verify(WINTRUST_DATA {
        dwUnionChoice: WTD_CHOICE_CATALOG,
        Anonymous: WINTRUST_DATA_0 { pCatalog: &mut member },
        ..Default::default()
    }))
}

/// Asks Windows. The pointers in `data` must be valid, which only the two callers above see to.
fn verify(data: WINTRUST_DATA) -> Signature {
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE,
        ..data
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // No window belongs to this check, so nothing is ever shown.
    let nobody = HWND(-1_isize as *mut _);
    // SAFETY: `data` has its size set, and what it points to outlives both calls. The second call frees the state.
    let (result, signer) = unsafe {
        let result = HRESULT(WinVerifyTrust(nobody, &mut action, (&raw mut data).cast()));
        let signer = signer(data.hWVTStateData);
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(nobody, &mut action, (&raw mut data).cast());
        (result, signer)
    };
    match (result, signer) {
        (HRESULT(0), Some(signer)) => Signature::Valid { signer },
        (TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN, None) => Signature::None,
        (_, signer) => Signature::NotValid { signer },
    }
}

/// The name in the certificate.
///
/// # Safety
///
/// `state` must come from [`WinVerifyTrust`] and not be closed yet. It may be empty.
unsafe fn signer(state: HANDLE) -> Option<String> {
    if state.is_invalid() {
        return None;
    }
    // SAFETY: each pointer is checked before it is followed, and all belong to the open state.
    unsafe {
        let data = WTHelperProvDataFromStateData(state);
        if data.is_null() {
            return None;
        }
        let first = WTHelperGetProvSignerFromChain(data, 0, false, 0);
        if first.is_null() {
            return None;
        }
        let certificate = WTHelperGetProvCertFromChain(first, 0).as_ref()?.pCert;
        if certificate.is_null() {
            return None;
        }
        let mut name = [0_u16; 256];
        // The length counts the end mark, so 1 is an empty name.
        let length = CertGetNameStringW(certificate, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut name)) as usize;
        (length > 1).then(|| String::from_utf16_lossy(&name[..length - 1]))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/security/signature.rs"]
mod tests;
