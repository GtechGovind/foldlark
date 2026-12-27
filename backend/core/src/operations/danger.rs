//! Decides which deletes need a question, and which need a second, clear yes.

use super::paths;
use crate::items::ItemPath;

/// Deleting more items than this at once is asked twice.
const MANY_ITEMS: u64 = 1_000;

/// Folders that Windows or the user cannot do without. The caller reads the real places from Windows.
#[derive(Clone, Debug, Default)]
pub struct ProtectedPlaces {
    /// Such as `C:\Windows`. Everything inside is protected too.
    pub system: Vec<ItemPath>,
    /// Such as `C:\Program Files`. Everything inside is protected too.
    pub programs: Vec<ItemPath>,
    /// User profiles, and folders such as Documents. Only the folder itself is protected, not each file inside.
    pub user: Vec<ItemPath>,
}

/// What is about to be deleted.
#[derive(Clone, Copy, Debug)]
pub struct DeleteRequest<'a> {
    /// The selected items. Resolve links and short names such as `PROGRA~1` first.
    pub items: &'a [ItemPath],
    /// All items, with everything inside folders. Counting may stop after 1,001.
    pub count: u64,
    /// Every item can go to a Recycle Bin. False on most USB and network drives.
    pub has_bin: bool,
    /// The user asked to skip the bin, with Shift Delete.
    pub skip_bin: bool,
}

/// Why a delete is dangerous.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Danger {
    WholeDrive,
    SystemFolder,
    ProgramFolder,
    UserFolder,
    ManyItems,
}

/// What to ask before deleting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteCheck {
    /// The items cannot come back. Say so, and ask once.
    pub permanent: bool,
    /// When not empty, ask a second time and name these reasons.
    pub dangers: Vec<Danger>,
}

/// Checks a delete before anything is touched.
pub fn check_delete(request: DeleteRequest, places: &ProtectedPlaces) -> DeleteCheck {
    // Split once: with 100,000 items, doing it for each pair would take seconds.
    let split = |places: &[ItemPath]| places.iter().map(|place| paths::parts(place)).collect::<Vec<_>>();
    let protected = [
        (Danger::SystemFolder, split(&places.system)),
        (Danger::ProgramFolder, split(&places.programs)),
        (Danger::UserFolder, split(&places.user)),
    ];
    let mut dangers = Vec::new();
    if request.count > MANY_ITEMS {
        dangers.push(Danger::ManyItems);
    }
    let mut add = |danger| {
        if !dangers.contains(&danger) {
            dangers.push(danger);
        }
    };
    for item in request.items {
        let item = paths::parts(item);
        if item.len() < 2 {
            add(Danger::WholeDrive);
        }
        for (danger, places) in &protected {
            // Deleting a folder that holds a protected place, such as `C:\Users`, deletes the place too.
            let holds = |place: &Vec<String>| place.starts_with(&item);
            let within = |place: &Vec<String>| *danger != Danger::UserFolder && item.starts_with(place);
            if places.iter().any(|place| holds(place) || within(place)) {
                add(*danger);
            }
        }
    }
    DeleteCheck { permanent: request.skip_bin || !request.has_bin, dangers }
}
