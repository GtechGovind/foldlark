//! Places of Windows that are no folders: their lists, and the names that Windows has for them.

use std::{io, path::PathBuf};

use backend_core::{
    logs::{Job, events},
    navigation::{Place, Tool},
};
use backend_system::{
    apps::{MyFolder, my_folder},
    folders::list_place,
    network::watch_cloud_roots,
};
use backend_system::{folders::PlaceItem, network::CloudRoot};

use crate::{Cancel, Events, Running, places::Places};

/// What Windows calls each place. The first name opens it, and all of them can be typed.
const NAMES: [(Place, &[&str]); 5] = [
    (
        Place::Tool(Tool::ThisPc),
        &[
            "shell:MyComputerFolder",
            "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            "::{0E5AAE11-A475-4c5b-AB00-C66DE400274E}",
        ],
    ),
    (Place::RecycleBin, &["shell:RecycleBinFolder", "::{645FF040-5081-101B-9F08-00AA002F954E}"]),
    (Place::Tool(Tool::Network), &["shell:NetworkPlacesFolder", "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}"]),
    (Place::Tool(Tool::Libraries), &["shell:Libraries", "::{031E4825-7B94-4dc3-B131-E946B44C8DD5}"]),
    (
        Place::Tool(Tool::ControlPanel),
        &[
            "shell:ControlPanelFolder",
            "::{26EE0668-A00A-44D7-9371-BEB064C98683}",
            "::{21EC2020-3AEA-1069-A2DD-08002B30309D}",
        ],
    ),
];

/// The list of one place while it is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceEvent {
    /// The next items, in the order of Windows.
    Items(Vec<PlaceItem>),
    Done,
    Failed(&'static str),
}

impl Places {
    /// Lists Network, Libraries or the Control Panel. The network takes its time, so items come one by one.
    pub fn list(&self, tool: &Tool) -> io::Result<Running<PlaceEvent>> {
        let name = name_of(tool);
        Running::start("place", move |events, cancel| {
            // Only a page without such a list gets here, and it has nothing to show.
            if let Some(name) = name {
                list(name, events, cancel);
            }
        })
    }

    /// The folders every user has, where they are now.
    pub fn my_folders(&self) -> Vec<PathBuf> {
        use MyFolder::{Desktop, Documents, Downloads, Music, Pictures, Videos};
        [Desktop, Documents, Downloads, Music, Pictures, Videos].into_iter().filter_map(my_folder).collect()
    }

    /// Sends the folders of all cloud services now, and again when one is set up or removed.
    pub fn cloud(&self) -> io::Result<Running<Vec<CloudRoot>>> {
        Running::start("cloud roots", |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            // Without that list in Windows there is no such service. The drives still show those with a letter.
            let _ = watch_cloud_roots(&stop, &mut |roots| _ = events.send(roots));
        })
    }

    /// What File Explorer calls this place, for a place that cannot be listed here.
    pub fn address(&self, tool: &Tool) -> Option<PathBuf> {
        name_of(tool).map(PathBuf::from)
    }
}

fn list(name: &str, events: &Events<PlaceEvent>, cancel: &Cancel) {
    let (job, mut count) = (Job::start(events::FOLDER_OPEN), 0);
    let result = list_place(name, &mut |item| {
        count += 1;
        !cancel.is_stopped() && events.send(PlaceEvent::Items(vec![item]))
    });
    match result {
        // Dropping the job logs that it was cancelled.
        Ok(()) if cancel.is_stopped() => {}
        Ok(()) => {
            job.done(Some(count));
            events.send(PlaceEvent::Done);
        }
        Err(error) => {
            job.failed(error.code());
            events.send(PlaceEvent::Failed(error.code()));
        }
    }
}

fn name_of(tool: &Tool) -> Option<&'static str> {
    NAMES.iter().find(|(place, _)| matches!(place, Place::Tool(named) if named == tool)).map(|(_, names)| names[0])
}

/// The place that `text` names in the way of Windows.
pub(crate) fn known(text: &str) -> Option<Place> {
    let text = text.trim();
    let found = NAMES.iter().find(|(_, names)| names.iter().any(|name| name.eq_ignore_ascii_case(text)));
    found.map(|(place, _)| place.clone())
}

#[cfg(test)]
#[path = "../tests/unit/windows_places.rs"]
mod tests;
