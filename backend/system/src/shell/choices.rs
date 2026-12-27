//! How the user set up File Explorer. Only reads: nothing of File Explorer is ever changed.

use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

use backend_core::{items::SortBy, settings::ExplorerChoices};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        System::Com::CoTaskMemFree,
        UI::Shell::{
            BHID_EnumItems, IEnumShellItems, IShellItem, IShellItem2, PropertiesSystem::PSGetPropertyKeyFromName,
            SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, Interface, w},
};

use super::{
    ShellError,
    registry::{Key, Value},
};
use crate::media::use_com;

const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
/// One key for each folder the user has opened, with how it was shown.
const VIEWS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\Bags";
/// The page "Home" of File Explorer, which holds its pins.
const HOME: &str = "shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}";
/// Where the columns for name, size, type and date are defined, as Windows stores it.
const FILE_COLUMNS: [u8; 16] =
    [0x30, 0xF1, 0x25, 0xB7, 0xEF, 0x47, 0x1A, 0x10, 0xA5, 0xF1, 0x02, 0x60, 0x8C, 0x9E, 0xEB, 0xAC];

/// How one folder was last shown.
#[derive(Clone, Copy, PartialEq, Eq)]
struct View {
    /// 1 is a list with columns, 3 is icons.
    mode: u32,
    icon_size: u32,
    sort: Option<(SortBy, bool)>,
}

/// Reads the options and what most folders look like. `root` is the user's part of the registry.
pub fn explorer_choices(root: &Key) -> Result<ExplorerChoices, ShellError> {
    let number = |name| -> Result<Option<u32>, ShellError> {
        Ok(root.read(&format!(r"{EXPLORER}\Advanced"), name)?.and_then(|value| value.number()))
    };
    let views = views(root)?;
    let shown = views.iter().map(|view| view.mode == 3);
    let as_icons = most(shown);
    let sizes = views.iter().filter(|view| view.mode == 3).map(|view| view.icon_size);
    Ok(ExplorerChoices {
        show_hidden: number("Hidden")?.map(|value| value == 1),
        show_protected: number("ShowSuperHidden")?.map(|value| value == 1),
        show_endings: number("HideFileExt")?.map(|value| value == 0),
        thumbnails: number("IconsOnly")?.map(|value| value == 0),
        one_click: root.read(EXPLORER, "ShellState")?.and_then(|state| opens_with_one_click(&state)),
        compact: number("UseCompactMode")?.map(|value| value == 1),
        starts_in_downloads: number("LaunchTo")?.map(|value| value == 3),
        as_icons,
        icon_size: most(sizes).and_then(|size| u16::try_from(size).ok()),
        sort: most(views.iter().filter_map(|view| view.sort)),
    })
}

/// The pinned folders in their order, also those that are gone.
pub fn explorer_pins() -> Result<Vec<PathBuf>, ShellError> {
    use_com();
    let mut pins = Vec::new();
    // SAFETY: every text outlives its call, and Windows' own memory is freed after copying.
    unsafe {
        let mut is_pinned = PROPERTYKEY::default();
        PSGetPropertyKeyFromName(w!("System.Home.IsPinned"), &mut is_pinned)?;
        let home: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(HOME), None)?;
        let items: IEnumShellItems = home.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut item = [None];
            let mut count = 0;
            items.Next(&mut item, Some(&mut count))?;
            let [Some(item)] = item else { break };
            let has_pin = item.cast::<IShellItem2>().and_then(|item| item.GetBool(&is_pinned));
            // A pin without a path, such as the Recycle Bin, has no folder to show here.
            if has_pin.is_ok_and(|pin| pin.as_bool())
                && let Ok(path) = item.GetDisplayName(SIGDN_FILESYSPATH)
            {
                pins.push(OsString::from_wide(path.as_wide()).into());
                CoTaskMemFree(Some(path.0.cast()));
            }
        }
    }
    Ok(pins)
}

fn views(root: &Key) -> Result<Vec<View>, ShellError> {
    let Some(folders) = root.open(VIEWS)? else { return Ok(Vec::new()) };
    let mut views = Vec::new();
    for folder in folders.names()? {
        let shell = format!(r"{folder}\Shell");
        let Some(kinds) = folders.open(&shell)? else { continue };
        for kind in kinds.names()? {
            let number = |name| kinds.read(&kind, name).ok().flatten().and_then(|value| value.number());
            if let (Some(mode), Some(icon_size)) = (number("LogicalViewMode"), number("IconSize")) {
                let sort = kinds.read(&kind, "Sort")?.and_then(|value| sort_of(value.bytes()));
                views.push(View { mode, icon_size, sort });
            }
        }
    }
    Ok(views)
}

/// 20 bytes with the number of columns at the end, and then for each its definition, its number and its direction.
fn sort_of(data: &[u8]) -> Option<(SortBy, bool)> {
    let number = |at: usize| Some(u32::from_le_bytes(*data.get(at..at + 4)?.first_chunk()?));
    if number(16)? != 1 || data.get(20..36)? != FILE_COLUMNS {
        return None;
    }
    let by = match number(36)? {
        10 => SortBy::Name,
        12 => SortBy::Size,
        14 => SortBy::Date,
        4 => SortBy::Type,
        _ => return None,
    };
    Some((by, number(40)? as i32 == -1))
}

/// The bit says that a click only selects.
fn opens_with_one_click(state: &Value) -> Option<bool> {
    state.bytes().get(4).map(|bits| bits & 0x20 == 0)
}

/// The value that is there most often. The first one of several.
fn most<T: PartialEq + Copy>(values: impl Iterator<Item = T>) -> Option<T> {
    let mut counts: Vec<(T, usize)> = Vec::new();
    for value in values {
        match counts.iter_mut().find(|(known, _)| *known == value) {
            Some((_, count)) => *count += 1,
            None => counts.push((value, 1)),
        }
    }
    let highest = counts.iter().map(|(_, count)| *count).max()?;
    counts.into_iter().find(|(_, count)| *count == highest).map(|(value, _)| value)
}

#[cfg(test)]
#[path = "../../tests/unit/shell/choices.rs"]
mod tests;
