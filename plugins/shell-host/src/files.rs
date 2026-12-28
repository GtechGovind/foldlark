//! The files a menu is for, in the forms that Windows hands to add-ons.

use std::path::Path;

use backend_system::operations::shell_path;
use plugin_api::shell::Target;
use windows::{
    Win32::{
        System::Com::IDataObject,
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, ILFree, IShellItem, IShellItemArray, SHCreateItemFromIDList,
            SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
        },
    },
    core::{HSTRING, Result},
};

/// Windows' own name for one file or folder. Plain memory, freed when dropped.
pub struct Name(*mut ITEMIDLIST);

// SAFETY: it is memory without ties to a thread, and it never changes.
unsafe impl Send for Name {}
// SAFETY: as above.
unsafe impl Sync for Name {}

impl Name {
    pub fn of(path: &Path) -> Result<Self> {
        let path = shell_path(path)?;
        let mut list = std::ptr::null_mut();
        // SAFETY: the text and `list` outlive the call, and the list is ours to free.
        unsafe { SHParseDisplayName(&HSTRING::from(path.as_path()), None, &mut list, 0, None) }?;
        Ok(Self(list))
    }

    pub fn item(&self) -> Result<IShellItem> {
        // SAFETY: the name lives through the call.
        unsafe { SHCreateItemFromIDList(self.0) }
    }

    pub fn as_ptr(&self) -> *const ITEMIDLIST {
        self.0
    }
}

impl Drop for Name {
    fn drop(&mut self) {
        // SAFETY: Windows made the list for us, and this is its only owner.
        unsafe { ILFree(Some(self.0)) };
    }
}

/// The folder and the files in it. Any thread may use it.
pub struct Files {
    pub folder: Name,
    pub items: Vec<Name>,
}

impl Files {
    pub fn of(target: &Target) -> Result<Self> {
        let items = target.items.iter().map(|item| Name::of(item)).collect::<Result<_>>()?;
        Ok(Self { folder: Name::of(&target.folder)?, items })
    }

    /// The files, or the folder itself when there are none. Only for the thread that asks.
    pub fn list(&self) -> Result<IShellItemArray> {
        let names: Vec<_> = match &self.items[..] {
            [] => vec![self.folder.as_ptr()],
            items => items.iter().map(Name::as_ptr).collect(),
        };
        // SAFETY: the names live through the call.
        unsafe { SHCreateShellItemArrayFromIDLists(&names) }
    }

    /// What a drop or an add-on gets. `None` for the empty space of a folder.
    pub fn data(&self) -> Result<Option<IDataObject>> {
        if self.items.is_empty() {
            return Ok(None);
        }
        // SAFETY: the list is alive.
        unsafe { self.list()?.BindToHandler(None, &BHID_DataObject) }.map(Some)
    }
}
