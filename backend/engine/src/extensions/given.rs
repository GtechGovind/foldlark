//! What an add-on gets: open files and what it may know about them, and never a path.

use std::{
    fs::{self, File},
    path::Path,
    time::UNIX_EPOCH,
};

use backend_core::settings::{Manifest, Want};
use backend_system::folders::long_path;
use plugin_api::extensions::Item;

use super::code;
use crate::operations::is_cloud_only;

/// An item as the add-on gets it, with only what it wants.
pub(super) struct Given {
    pub item: Item,
    pub file: Option<File>,
}

impl Given {
    pub fn new(manifest: &Manifest, path: &Path) -> Result<Self, &'static str> {
        let exact = long_path(path).map_err(|_| "not_found")?;
        let data = fs::metadata(&exact).map_err(code)?;
        let mut item = Item { is_folder: data.is_dir(), ..Item::default() };
        if manifest.wants(Want::Names) {
            item.name = path.file_name().map(|name| name.to_string_lossy().into_owned());
            item.size = data.is_file().then_some(data.len());
            let since = data.modified().ok().and_then(|changed| changed.duration_since(UNIX_EPOCH).ok());
            item.changed = since.and_then(|since| i64::try_from(since.as_secs()).ok());
        }
        let mut file = None;
        if manifest.wants(Want::Read) && data.is_file() {
            // Reading it would bring all of it here.
            if is_cloud_only(&data) {
                return Err("addon_online");
            }
            file = Some(File::open(&exact).map_err(code)?);
        }
        Ok(Self { item, file })
    }
}
