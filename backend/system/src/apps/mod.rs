//! Installed apps and Settings pages.

mod recent;
mod settings_pages;

pub use recent::{Look, RecentItem, downloads_folder, is_on_network, last_starts, look, recent_items, start_of_today};
pub use settings_pages::{SETTINGS_PAGES, SettingsPage};

use crate::media::{MediaError, Pixels, from_shell_bitmap, prepare_icons, use_com};
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::DeleteObject,
        System::Com::CoTaskMemFree,
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItemImageFactory, KF_FLAG_DEFAULT,
            SHCreateItemFromParsingName, SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
            SIIGBF_ICONONLY,
        },
    },
    core::{HSTRING, PWSTR},
};

/// Apps sent in one batch.
const BATCH: usize = 32;

/// An app that Windows can start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The name as the Start menu shows it.
    pub name: String,
    /// What Windows starts it by: `shell:AppsFolder\<launch_id>`.
    pub launch_id: String,
}

/// Why apps could not be listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppsError {
    Windows,
}

impl AppsError {
    /// A short fixed reason for logs and messages.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Windows => "windows_error",
        }
    }
}

impl From<windows::core::Error> for AppsError {
    fn from(_: windows::core::Error) -> Self {
        Self::Windows
    }
}

/// Lists the installed apps, unsorted. Call it again to notice new and removed ones.
pub fn list_apps(stopped: &dyn Fn() -> bool, on_batch: &mut dyn FnMut(Vec<App>)) -> Result<(), AppsError> {
    use_com();
    // SAFETY: a plain request for a known folder and its items.
    let items: IEnumShellItems = unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        folder.BindToHandler(None, &BHID_EnumItems)?
    };
    let mut batch = Vec::with_capacity(BATCH);
    while !stopped() {
        let mut next = [None];
        // SAFETY: `next` has room for the one item that is asked for.
        unsafe { items.Next(&mut next, None)? };
        let [Some(item)] = next else { break };
        // An app that is being removed right now may have no name any more.
        if let (Ok(name), Ok(launch_id)) = (text(&item, SIGDN_NORMALDISPLAY), text(&item, SIGDN_PARENTRELATIVEPARSING))
        {
            batch.push(App { name, launch_id });
        }
        if batch.len() == BATCH {
            on_batch(std::mem::take(&mut batch));
        }
    }
    if !batch.is_empty() {
        on_batch(batch);
    }
    Ok(())
}

/// The icon of an app, at most `size` pixels on each side.
pub fn load_app_icon(launch_id: &str, size: u32) -> Result<Pixels, MediaError> {
    prepare_icons();
    let size = size.clamp(16, 256);
    let address = HSTRING::from(format!("shell:AppsFolder\\{launch_id}"));
    let side = size as i32;
    // SAFETY: `address` lives during the call. The bitmap is ours and is freed after its last use.
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&address, None).map_err(|_| MediaError::NotFound)?;
        let bitmap = item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)?;
        let pixels = from_shell_bitmap(bitmap, size);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

fn text(item: &IShellItem, kind: SIGDN) -> Result<String, windows::core::Error> {
    // SAFETY: Windows gives text that ends with a zero, and we free it after copying.
    unsafe {
        let text: PWSTR = item.GetDisplayName(kind)?;
        let copy = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        Ok(copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Names of the owner's apps must never be printed, so checks give only numbers.

    fn all_apps() -> Vec<App> {
        let mut apps = Vec::new();
        list_apps(&|| false, &mut |batch| apps.extend(batch)).unwrap();
        apps
    }

    #[test]
    fn apps_have_a_name_and_a_launch_id_and_the_first_have_icons() {
        let apps = all_apps();
        assert!(apps.len() > 5);
        assert!(apps.iter().all(|app| !app.name.is_empty() && !app.launch_id.is_empty()));
        for app in apps.iter().take(5) {
            let icon = load_app_icon(&app.launch_id, 48).unwrap();
            assert!(icon.width <= 48 && icon.height <= 48);
            assert!(icon.rgba.chunks(4).any(|pixel| pixel[3] > 0));
        }
    }

    #[test]
    fn stopping_ends_the_list() {
        let mut batches = 0;
        list_apps(&|| true, &mut |_| batches += 1).unwrap();
        assert_eq!(batches, 0);
    }

    #[test]
    fn a_removed_app_has_no_icon_but_does_no_harm() {
        assert_eq!(load_app_icon("No.Such.App_0!App", 48), Err(MediaError::NotFound));
    }
}
