//! Cameras, phones and memory cards: which are here, what is new on them, and what a phone holds.

use std::{io, path::PathBuf, sync::Mutex};

use backend_core::operations::names::clean_name;
use backend_system::{
    drives::{DriveKind, DriveState, OpenPhone, has_camera_folder, list_drives, list_phones, watch_devices},
    operations::OperationError,
};

use crate::{
    Cancel, Events, Running,
    operations::{
        Import,
        camera::{self, Phone, PhoneItem, Source},
        import::{Here, Match, only_in},
    },
};

/// Items of a phone that are sent together, because each takes it some time.
const TOGETHER: usize = 32;

#[derive(Clone, Copy)]
pub struct Cameras;

/// What is on a camera. The numbers grow until `is_done`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OnCamera {
    pub new: usize,
    pub new_size: u64,
    pub here: usize,
    /// Only the import can tell, because it compares the content.
    pub unsure: usize,
    pub is_done: bool,
}

impl Cameras {
    /// Sends what can be read from now, and again each time something is plugged in, taken out or unlocked.
    pub fn watch(&self) -> io::Result<Running<Vec<Source>>> {
        Running::start("cameras", |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            events.send(sources(cancel));
            watch_devices(&stop, &mut || {
                // A phone that was unlocked is the same one, but shows more now. So this is always news.
                events.send(sources(cancel));
            });
        })
    }

    /// Counts what `import` would bring. An error is a short fixed reason.
    pub fn look(&self, import: Import) -> io::Result<Running<Result<OnCamera, &'static str>>> {
        Running::start("look at camera", move |events, cancel| {
            if let Err(reason) = look(&import, events, cancel) {
                events.send(Err(reason.code()));
            }
        })
    }

    /// What is in a folder of a phone, or in the phone itself. Comes in parts.
    pub fn inside(
        &self,
        phone: Phone,
        folder: Option<String>,
    ) -> io::Result<Running<Result<Vec<PhoneItem>, &'static str>>> {
        Running::start("phone", move |events, cancel| {
            let mut items = Vec::new();
            let mut has_any = false;
            let read = OpenPhone::open(&phone.id).and_then(|open| {
                open.inside(folder.as_deref(), &|| cancel.is_stopped(), &mut |item| {
                    has_any = true;
                    items.push(PhoneItem { name: clean_name(&item.name), ..item });
                    if items.len() >= TOGETHER {
                        events.send(Ok(std::mem::take(&mut items)));
                    }
                })
            });
            let is_locked = folder.is_none() && !has_any;
            events.send(match read.map_err(OperationError::from) {
                Ok(()) if is_locked => Err(OperationError::AccessDenied.code()),
                Ok(()) => Ok(items),
                Err(OperationError::AccessDenied) => Err(OperationError::AccessDenied.code()),
                Err(_) => Err(OperationError::DriveGone.code()),
            });
        })
    }
}

fn sources(cancel: &Cancel) -> Vec<Source> {
    let cards = Mutex::new(Vec::<PathBuf>::new());
    // The backend logs why. Then there are only phones.
    let _ = list_drives(&|| cancel.is_stopped(), &mut |drive| {
        let can_be = matches!(drive.kind, DriveKind::Removable | DriveKind::Fixed);
        if can_be && matches!(drive.state, DriveState::Ready(_)) && has_camera_folder(&drive.root) {
            cards.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(drive.root);
        }
    });
    let mut cards = cards.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    cards.sort();
    let phones = list_phones().unwrap_or_default();
    cards.into_iter().map(Source::Card).chain(phones.into_iter().map(Source::Phone)).collect()
}

fn look(
    import: &Import,
    events: &Events<Result<OnCamera, &'static str>>,
    cancel: &Cancel,
) -> Result<(), OperationError> {
    let stopped = || cancel.is_stopped();
    let camera = camera::open(&import.from)?;
    let here = Here::read(&import.to, &stopped);
    let mut found = OnCamera::default();
    camera.shots(&import.what, &stopped, &mut |shot| {
        match here.find(&shot, only_in(import, &shot).as_deref()) {
            Match::Here => found.here += 1,
            Match::Maybe => found.unsure += 1,
            Match::New => {
                found.new += 1;
                found.new_size += shot.size;
            }
        }
        if (found.new + found.here + found.unsure) % TOGETHER == 0 {
            events.send(Ok(found));
        }
    })?;
    if !stopped() {
        events.send(Ok(OnCamera { is_done: true, ..found }));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/cameras.rs"]
mod tests;
