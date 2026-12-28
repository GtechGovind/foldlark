use backend_core::items::ItemKind;
use plugin_api::remote::Entry;

use super::Place;
use crate::{
    session::{NOT_FOUND, Problem, join},
    stop::Stop,
};

/// Deeper than this is no real folder, but a server that plays with us.
const DEEPEST: usize = 256;
/// More does not fit into memory.
const MOST: usize = 5_000_000;

/// One item of a tree.
#[derive(Debug)]
pub struct Item {
    /// Below the top one, with `/` between names. Empty for the top one itself.
    pub path: String,
    pub entry: Entry,
}

impl Item {
    /// A link inside a folder is never followed, because it can lead back to where we came from.
    pub fn is_link_to_folder(&self) -> bool {
        self.entry.is_link && self.entry.kind == ItemKind::Folder && !self.path.is_empty()
    }

    /// The kind of the item itself. A link is a file, whatever it points to.
    pub fn own_kind(&self) -> ItemKind {
        if self.entry.is_link { ItemKind::File } else { self.entry.kind }
    }
}

/// `top` and everything inside, with folders before what is in them. When `top` is a link to a folder, `follows` says
/// whether that folder is meant. Whoever takes things away must not, because it belongs to somebody else.
pub fn walk(top: &Place, follows: bool, stop: &Stop) -> Result<Vec<Item>, Problem> {
    let entry = top.look(stop)?.ok_or(NOT_FOUND)?;
    let goes_in = entry.kind == ItemKind::Folder && (follows || !entry.is_link);
    let mut items = vec![Item { path: String::new(), entry }];
    let mut folders = if goes_in { vec![(String::new(), 0)] } else { Vec::new() };
    while let Some((folder, depth)) = folders.pop() {
        stop.check()?;
        for entry in top.inside(&folder).list(stop)? {
            let path = join(&folder, &entry.name);
            if entry.kind == ItemKind::Folder && !entry.is_link {
                folders.push((path.clone(), depth + 1));
            }
            items.push(Item { path, entry });
        }
        if depth > DEEPEST || items.len() > MOST {
            return Err("too_many");
        }
    }
    Ok(items)
}
