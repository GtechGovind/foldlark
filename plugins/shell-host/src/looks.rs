//! Icons, small pictures and badges that other programs make for files. One file at a time, because a program that
//! crashes takes us with it, and the app then knows which file it was.

use std::path::Path;

use backend_system::{media::from_icon, shell::registry::Key};
use plugin_api::{
    Reply,
    shell::{Badge, Image, LookAt, LookPart},
};
use windows::{
    Win32::{
        Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        System::SystemServices::{SFGAO_LINK, SFGAO_SHARE},
        UI::{
            Controls::{IImageList, ILD_TRANSPARENT},
            Shell::{
                IDO_SHGIOI_LINK, IDO_SHGIOI_SHARE, IDO_SHGIOI_SLOWFILE, IShellItem, SHFILEINFOW, SHGFI_ICON,
                SHGFI_OVERLAYINDEX, SHGetFileInfoW, SHGetIconOverlayIndexW, SHGetImageList, SHIL_EXTRALARGE,
                SHIL_JUMBO, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
            },
            WindowsAndMessaging::DestroyIcon,
        },
    },
    core::HSTRING,
};

use crate::{
    files::Name,
    jobs::{Job, LIMIT, ask_all},
    kinds::kinds_of,
    pictures::{image, picture_of},
};

const LARGEST: u32 = 512;
/// Larger lists have their badges in the large size.
const EXTRA_LARGE: u32 = 48;
/// Who makes small pictures of a kind of file is written below one of these, the second for old programs.
const MAKERS: [&str; 2] = ["{e357fccd-a995-4576-b01f-234630154e96}", "{BB2E617C-0920-11d1-9A0B-00C04FC2D6C1}"];

/// Everything found about one file.
#[derive(Default)]
struct Look {
    icon: Option<Image>,
    inside: Option<Image>,
    badges: Vec<Badge>,
}

pub fn looks(files: Vec<LookAt>, edge: u32, reply: &Reply) -> Result<(), &'static str> {
    let edge = edge.clamp(16, LARGEST);
    for (at, file) in files.into_iter().enumerate() {
        if !reply.part(&LookPart::Begins(at)) {
            break;
        }
        // Without an answer in time the file keeps the look it has.
        let id = file.path.to_string_lossy().into_owned();
        let job = Job { id, ask: Box::new(move || look(&file, edge)) };
        ask_all(vec![job], LIMIT, &|| !reply.is_cancelled(), &mut |_, answer| {
            let Some(look) = answer else { return };
            if let Some(icon) = look.icon {
                reply.part(&LookPart::Icon(at, icon));
            }
            if let Some(inside) = look.inside {
                reply.part(&LookPart::Inside(at, inside));
            }
            if !look.badges.is_empty() {
                reply.part(&LookPart::Badges(at, look.badges));
            }
        });
    }
    Ok(())
}

fn look(file: &LookAt, edge: u32) -> Look {
    let Ok(item) = Name::of(&file.path).and_then(|name| name.item()) else { return Look::default() };
    let kinds = if file.icon || file.inside { kinds_of(&file.path) } else { Vec::new() };
    Look {
        icon: (file.icon && has_own_icon(&kinds)).then(|| picture_of(&item, edge, SIIGBF_ICONONLY)).flatten(),
        inside: (file.inside && has_maker(&kinds)).then(|| picture_of(&item, edge, SIIGBF_THUMBNAILONLY)).flatten(),
        badges: badges(&file.path, &item, edge),
    }
}

/// Whether each file of this kind may have another icon.
fn has_own_icon(kinds: &[String]) -> bool {
    let classes = Key::of_classes();
    kinds.iter().any(|kind| {
        classes.text(&format!(r"{kind}\shellex\IconHandler"), "").is_some()
            || classes.text(&format!(r"{kind}\DefaultIcon"), "").is_some_and(|icon| icon.contains("%1"))
    })
}

fn has_maker(kinds: &[String]) -> bool {
    let classes = Key::of_classes();
    kinds.iter().any(|kind| MAKERS.iter().any(|maker| classes.text(&format!(r"{kind}\shellex\{maker}"), "").is_some()))
}

fn badges(path: &Path, item: &IShellItem, edge: u32) -> Vec<Badge> {
    // SAFETY: the item is alive. It also says when only some of them are there, which is no error.
    let has = unsafe { item.GetAttributes(SFGAO_LINK | SFGAO_SHARE) }.unwrap_or_default();
    let mut badges = Vec::new();
    badges.extend(has.contains(SFGAO_LINK).then_some(Badge::Link));
    badges.extend(has.contains(SFGAO_SHARE).then_some(Badge::Shared));
    badges.extend(other_badge(path, edge).map(Badge::Other));
    badges
}

/// The badge that another program puts on this file, such as "saved to the cloud".
fn other_badge(path: &Path, edge: u32) -> Option<Image> {
    let mut info = SHFILEINFOW::default();
    let size = size_of::<SHFILEINFOW>() as u32;
    let list = if edge > EXTRA_LARGE { SHIL_JUMBO } else { SHIL_EXTRALARGE };
    // SAFETY: the texts and `info` outlive the calls, and both icons are ours to free.
    unsafe {
        let how = SHGFI_ICON | SHGFI_OVERLAYINDEX;
        let found = SHGetFileInfoW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size, how);
        if found == 0 {
            return None;
        }
        let _ = DestroyIcon(info.hIcon);
        // The number of the badge is in the highest byte.
        let badge = (info.iIcon as u32 >> 24) as i32;
        let ours = [IDO_SHGIOI_LINK as i32, IDO_SHGIOI_SHARE as i32, IDO_SHGIOI_SLOWFILE as i32];
        if badge == 0 || ours.iter().any(|ours| SHGetIconOverlayIndexW(None, *ours) == badge) {
            return None;
        }
        let icons: IImageList = SHGetImageList(list as i32).ok()?;
        let icon = icons.GetIcon(icons.GetOverlayImage(badge).ok()?, ILD_TRANSPARENT.0).ok()?;
        let pixels = from_icon(icon, edge);
        let _ = DestroyIcon(icon);
        pixels.ok().map(image)
    }
}

#[cfg(test)]
#[path = "../tests/unit/looks.rs"]
mod tests;
