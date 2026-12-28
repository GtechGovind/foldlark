//! How much would come from the cloud when files are read. It only looks at names and attributes, so nothing comes.

use std::{
    ffi::c_void,
    fs::{self, Metadata},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use backend_core::operations::download::Download;
use windows::{
    Win32::Storage::{
        CloudFilters::{CF_SYNC_ROOT_BASIC_INFO, CF_SYNC_ROOT_INFO_BASIC, CfGetSyncRootInfoByPath},
        FileSystem::{FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN},
    },
    core::HSTRING,
};

use super::{CloudRoot, cloud_roots};
use crate::folders::long_path;

/// Nobody waits longer for a number. What was not looked at by then counts as unknown.
const LIMIT: Duration = Duration::from_secs(5);

/// What reading `items` would download. With `to`, they move there, and within one cloud folder that downloads nothing.
pub fn downloads(items: &[PathBuf], to: Option<&Path>, stopped: &dyn Fn() -> bool) -> Download {
    let started = Instant::now();
    let target = to.and_then(cloud_folder);
    let mut waiting = Vec::new();
    // Many items mostly lie in one folder, and the services are listed at most once.
    let (mut last, mut roots) = (None, None);
    for item in items {
        let parent = item.parent();
        if last.is_none_or(|(known, _)| known != parent) {
            last = Some((parent, parent.and_then(cloud_folder)));
        }
        let own = last.and_then(|(_, own)| own);
        let own = own.or_else(|| item.is_dir().then(|| cloud_folder(item)).flatten());
        if own.is_some() {
            if own != target {
                waiting.push(item.clone());
            }
        } else if item.is_dir() {
            // It may still hold the folder of a service.
            let roots: &Vec<CloudRoot> = roots.get_or_insert_with(cloud_roots);
            waiting.extend(roots.iter().map(|root| &root.folder).filter(|root| root.starts_with(item)).cloned());
        }
    }
    let mut download = Download::default();
    while let Some(path) = waiting.pop() {
        if stopped() || started.elapsed() > LIMIT {
            download.is_partial = true;
            break;
        }
        let Ok(long) = long_path(&path) else { continue };
        // What is gone downloads nothing. The action itself says that it is gone.
        let Ok(data) = fs::symlink_metadata(&long) else { continue };
        if !data.is_dir() {
            add(&mut download, &data);
            continue;
        }
        // The service has not even told what is inside, and looking would make it fetch that.
        if data.file_attributes() & FILE_ATTRIBUTE_RECALL_ON_OPEN.0 != 0 {
            download.is_partial = true;
            continue;
        }
        let Ok(entries) = fs::read_dir(&long) else {
            download.is_partial = true;
            continue;
        };
        for entry in entries.flatten() {
            match entry.metadata() {
                Ok(data) if data.is_dir() => waiting.push(path.join(entry.file_name())),
                Ok(data) => add(&mut download, &data),
                Err(_) => download.is_partial = true,
            }
        }
    }
    download
}

fn add(download: &mut Download, data: &Metadata) {
    let away = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN;
    if data.file_attributes() & away.0 != 0 {
        download.files += 1;
        download.bytes += data.len();
    }
}

/// The number of the cloud folder that holds `path`. `None` when no service keeps it in step.
fn cloud_folder(path: &Path) -> Option<i64> {
    let mut info = CF_SYNC_ROOT_BASIC_INFO::default();
    let (place, size) = ((&raw mut info).cast::<c_void>(), size_of::<CF_SYNC_ROOT_BASIC_INFO>() as u32);
    // SAFETY: the buffer is passed with its size, and all of it lives until the call returns.
    unsafe { CfGetSyncRootInfoByPath(&HSTRING::from(path), CF_SYNC_ROOT_INFO_BASIC, place, size, None) }.ok()?;
    Some(info.SyncRootFileId)
}
