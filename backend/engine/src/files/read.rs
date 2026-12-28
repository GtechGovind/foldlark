//! Reads what a place holds: a folder, an archive, a server or the Recycle Bin.

use backend_core::{
    items::{Item, ItemPath},
    logs::{Job, events},
    navigation::{Place, is_remote, nearest_folder},
};
use backend_system::{
    drives::linux_path,
    folders::list_folder,
    operations::{OperationError, list_recycle_bin},
};

use super::{Gather, InBin, OnBatch};
use crate::{
    Cancel,
    archives::{Archives, CANCELLED, InArchive},
    remote::places,
};

/// Linux says itself who may read what, and signing in to Windows does not help.
pub(super) fn is_linux(place: &Place) -> bool {
    matches!(place, Place::Folder(folder) if linux_path(folder).is_some())
}

pub(super) fn above(place: &Place, code: &str, archives: &Archives) -> Option<ItemPath> {
    match place {
        Place::Folder(folder) if code == "not_found" => nearest_folder(folder.parent()?, |folder| {
            places::is_folder(folder) || archives.is_folder(folder, &|| false)
        }),
        _ => None,
    }
}

/// Reads all of `place` and gives it to `on_batch` in parts. Says so when it is in an archive.
pub(super) fn read(
    place: &Place,
    gather: Option<&Gather>,
    archives: &Archives,
    cancel: &Cancel,
    on_batch: OnBatch,
) -> Result<Option<InArchive>, &'static str> {
    let stopped = || cancel.is_stopped();
    if let Some(gather) = gather {
        return gather(cancel, on_batch).map(|()| None);
    }
    match place {
        Place::Home | Place::Settings | Place::Photos | Place::List(_) | Place::Tool(_) => Ok(None),
        Place::Folder(folder) if archives.split(folder).is_some() => {
            let job = Job::start(events::FOLDER_OPEN);
            match archives.list(folder, &stopped) {
                Ok((items, archive)) => {
                    job.done(Some(items.len() as u64));
                    on_batch(items, Vec::new());
                    Ok(Some(archive))
                }
                Err(CANCELLED) => Ok(None),
                Err(code) => {
                    job.failed(code);
                    Err(code)
                }
            }
        }
        Place::Folder(folder) if is_remote(folder) => {
            let job = Job::start(events::REMOTE_OPEN);
            let mut count = 0;
            let listed = places::list(folder, &stopped, &mut |entries| {
                count += entries.len() as u64;
                on_batch(entries.into_iter().map(places::item).collect(), Vec::new());
            });
            match listed {
                Ok(()) => job.done(Some(count)),
                Err(OperationError::Cancelled) => drop(job),
                Err(error) => {
                    job.failed(error.code());
                    return Err(error.code());
                }
            }
            Ok(None)
        }
        Place::Folder(folder) => list_folder(folder, &stopped, &mut |items| on_batch(items, Vec::new()))
            .map(|_| None)
            .map_err(|error| error.code()),
        Place::RecycleBin => list_bin(&stopped, on_batch).map(|()| None),
    }
}

pub(super) fn list_bin(stopped: &dyn Fn() -> bool, on_batch: OnBatch) -> Result<(), &'static str> {
    let job = Job::start(events::FOLDER_OPEN);
    let mut count = 0;
    let listed = list_recycle_bin(stopped, &mut |found| {
        if count == 0 {
            job.step(".first_rows", Some(found.len() as u64));
        }
        count += found.len() as u64;
        let split = found.into_iter().map(|found| {
            // In the bin, the date that matters is when it was deleted.
            let item = Item { modified: found.deleted, ..found.item };
            (item, InBin { path: found.in_bin, original: found.original })
        });
        let (items, bin) = split.unzip();
        on_batch(items, bin);
    });
    match listed {
        Ok(()) => job.done(Some(count)),
        Err(OperationError::Cancelled) => drop(job),
        Err(error) => {
            job.failed(error.code());
            return Err(error.code());
        }
    }
    Ok(())
}
