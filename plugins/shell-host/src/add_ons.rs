//! Finds in the registry which parts of other programs have something for a menu. Runs none of them.

use backend_system::{network::CloudService, shell::registry::Key};
use plugin_api::shell::{AddOn, Entry};
use windows::core::GUID;

use crate::{
    classic,
    cloud::{file_of, is_from},
    command,
    files::Files,
    modern,
    rules::Rules,
    verbs,
};

/// What Windows adds itself and the app has too, or what only works inside File Explorer.
const NOT_NEEDED: [GUID; 9] = [
    // Open with.
    GUID::from_u128(0x09799afb_ad67_11d1_abcd_00c04fc30936),
    // Send to.
    GUID::from_u128(0x7ba4c740_9e81_11cf_99d3_00aa004ae837),
    // Copy as path.
    GUID::from_u128(0xf3d06e7c_1e45_4a26_847e_f9fcdee59be0),
    // New.
    GUID::from_u128(0xd969a300_e7ff_11d0_a93b_00a0c90f2719),
    // Pin to Start, twice, and to the taskbar.
    GUID::from_u128(0xa2a9545d_a0c2_42b4_9708_a0b2badd77c8),
    GUID::from_u128(0x470c0ebd_5d73_4d58_9ced_e91e22e23282),
    GUID::from_u128(0x90aa3a4e_1cba_4233_b8bb_535773d48449),
    // Older versions, which is a page of Properties.
    GUID::from_u128(0x596ab062_b4d2_4215_9f74_e9109b0a8153),
    // Where a library keeps its files.
    GUID::from_u128(0x3dad6c5d_2167_4cae_9914_f99e41c12cfa),
];

/// One add-on, and how to ask it.
pub struct Found {
    pub add_on: AddOn,
    /// The key below the classes that names it.
    kind: String,
    how: How,
}

enum How {
    Classic(GUID),
    Command(GUID),
    Verb(verbs::Verb),
}

impl Found {
    fn class(&self) -> Option<GUID> {
        match &self.how {
            How::Classic(class) | How::Command(class) => Some(*class),
            How::Verb(_) => None,
        }
    }

    /// Asks for its entries. This runs code of the other program, so it needs a thread of its own.
    pub fn entries(&self, files: &Files) -> Result<Vec<Entry>, &'static str> {
        match &self.how {
            How::Classic(class) => classic::entries(class, &self.kind, files),
            How::Command(class) => command::entries(class, files),
            How::Verb(verb) => Ok(vec![verb.entry()]),
        }
    }
}

/// Everything registered for these kinds: first what programs wrote as plain commands, then those of packages, then
/// the classic add-ons. What an administrator blocked is left out.
/// For files dragged with the right button there are only the latter. `service` keeps the files in step.
pub fn find(kinds: &[String], count: usize, is_drop: bool, service: Option<&CloudService>) -> Vec<Found> {
    let classes = Key::of_classes();
    let mut found: Vec<Found> = Vec::new();
    let mut verbs_seen = Vec::new();
    let has_class = |class: &GUID| {
        service.is_some_and(|service| file_of(class, &classes).is_some_and(|file| is_from(service, &file)))
    };
    for kind in kinds.iter().filter(|_| !is_drop) {
        for (name, verb) in verbs::of_kind(kind, count) {
            // The more special kind comes first and counts.
            if verbs_seen.contains(&name) {
                continue;
            }
            let is_cloud = verb.handler.as_ref().is_some_and(has_class);
            let add_on = AddOn { id: format!("verb:{name}"), name: verb.label.clone(), is_cloud };
            let how = verb.handler.map_or(How::Verb(verb), How::Command);
            verbs_seen.push(name);
            found.push(Found { add_on, kind: kind.clone(), how });
        }
    }
    for modern in modern::all().iter().filter(|_| !is_drop) {
        let is_cloud = service.is_some_and(|service| match &service.program {
            Some(_) => is_from(service, &modern.folder),
            // Nobody says whose files these are, and a command that does not fit them hides itself.
            None => modern.kind == modern::CLOUD,
        });
        if !(kinds.contains(&modern.kind) || is_cloud && modern.kind == modern::CLOUD) {
            continue;
        }
        let id = braces(&modern.class);
        if found.iter().all(|found| found.add_on.id != id) {
            let add_on = AddOn { id, name: modern.package.clone(), is_cloud };
            found.push(Found { add_on, kind: modern.kind.clone(), how: How::Command(modern.class) });
        }
    }
    let list = if is_drop { "DragDropHandlers" } else { "ContextMenuHandlers" };
    for kind in kinds {
        let path = format!(r"{kind}\shellex\{list}");
        let Ok(Some(key)) = classes.open(&path) else { continue };
        for name in key.names() {
            let class = key.text(&name, "").as_deref().and_then(parse).or_else(|| parse(&name));
            let Some(class) = class.filter(|class| !NOT_NEEDED.contains(class)) else { continue };
            let id = braces(&class);
            if found.iter().all(|found| found.add_on.id != id) {
                let name = if parse(&name).is_none() { name } else { name_of(&classes, &id) };
                let add_on = AddOn { id, name, is_cloud: has_class(&class) };
                found.push(Found { add_on, kind: kind.clone(), how: How::Classic(class) });
            }
        }
    }
    let rules = Rules::now();
    found.retain(|found| found.class().is_none_or(|class| rules.allows(&class)));
    found
}

/// What the class calls itself. Few leave it out.
fn name_of(classes: &Key, class: &str) -> String {
    let name = classes.text(&format!(r"CLSID\{class}"), "").filter(|name| !name.trim().is_empty());
    name.unwrap_or_else(|| class.into())
}

/// Reads a class as the registry writes it, such as `{09799AFB-AD67-11D1-ABCD-00C04FC30936}`.
pub fn parse(text: &str) -> Option<GUID> {
    let inside = text.trim().strip_prefix('{')?.strip_suffix('}')?;
    let is_right = inside.len() == 36
        && inside.char_indices().all(|(at, letter)| match at {
            8 | 13 | 18 | 23 => letter == '-',
            _ => letter.is_ascii_hexdigit(),
        });
    if !is_right {
        return None;
    }
    u128::from_str_radix(&inside.replace('-', ""), 16).ok().map(GUID::from_u128)
}

pub fn braces(class: &GUID) -> String {
    format!("{{{class:?}}}")
}

#[cfg(test)]
#[path = "../tests/unit/add_ons.rs"]
mod tests;
