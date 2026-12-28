//! What is in a bucket.

use std::time::{Duration, SystemTime};

use backend_core::items::ItemKind;
use plugin_api::remote::Entry;

use super::{
    super::{
        decode, safe_name,
        xml::{Part, Xml},
    },
    Place, S3,
};
use crate::{session::Problem, time::from_iso};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Object {
    pub key: String,
    pub size: u64,
    pub modified: Option<u64>,
}

/// A thousand names at most. `next` asks for more.
#[derive(Default)]
pub struct Page {
    pub objects: Vec<Object>,
    pub folders: Vec<String>,
    pub next: Option<String>,
}

impl Page {
    pub fn read(document: &str) -> Self {
        let mut page = Self::default();
        let mut object = Object::default();
        let (mut text, mut is_folder) = (String::new(), false);
        // Names are encoded, because XML cannot hold every letter.
        let name = |text: &str| String::from_utf8(decode(&text.replace('+', " "))?).ok();
        for part in Xml::new(document) {
            match part {
                Part::Start(own) => {
                    is_folder |= own == "CommonPrefixes";
                    text.clear();
                }
                Part::Text(more) => text.push_str(&more),
                Part::End("Key") => object.key = name(&text).unwrap_or_default(),
                Part::End("Size") => object.size = text.trim().parse().unwrap_or_default(),
                Part::End("LastModified") => object.modified = from_iso(text.trim()),
                Part::End("Contents") => {
                    let object = std::mem::take(&mut object);
                    page.objects.extend((!object.key.is_empty()).then_some(object));
                }
                Part::End("Prefix") if is_folder => page.folders.extend(name(&text)),
                Part::End("CommonPrefixes") => is_folder = false,
                Part::End("NextContinuationToken") => page.next = Some(std::mem::take(&mut text)),
                Part::End(_) => {}
            }
        }
        page
    }

    /// Everything right inside `folder`. What stands for the folder itself is left out.
    pub fn entries(&self, folder: &str) -> Vec<Entry> {
        let own = |key: &str| safe_name(key.strip_prefix(folder)?.as_bytes());
        let folders = self.folders.iter().filter_map(|key| own(key.strip_suffix('/')?)).map(folder_entry);
        let files = self.objects.iter().filter_map(|file| Some(file_entry(own(&file.key)?, file.size, file.modified)));
        folders.chain(files).collect()
    }
}

pub fn folder_entry(name: String) -> Entry {
    Entry { kind: ItemKind::Folder, ..file_entry(name, 0, None) }
}

pub fn file_entry(name: String, size: u64, modified: Option<u64>) -> Entry {
    let modified = modified.map(|seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds));
    Entry { name, kind: ItemKind::File, size, modified, is_link: false, mode: None }
}

impl S3 {
    pub fn buckets(&self) -> Result<Vec<Entry>, Problem> {
        let text = self.text("GET", "/", &[], &[], &[])?;
        // The owner has a name too, but not one that is called "Name".
        let names = super::super::xml::texts(&text, "Name");
        Ok(names.iter().filter_map(|name| safe_name(name.as_bytes())).map(folder_entry).collect())
    }

    /// One page of the names that begin with that of `folder`, up to the next `until`.
    pub fn page(&self, folder: &Place, until: Option<&str>, next: Option<&str>, most: u32) -> Result<Page, Problem> {
        let most = most.to_string();
        let mut parts =
            vec![("list-type", "2"), ("encoding-type", "url"), ("max-keys", &most), ("prefix", &folder.key)];
        parts.extend(until.map(|until| ("delimiter", until)));
        parts.extend(next.map(|next| ("continuation-token", next)));
        let bucket = folder.with(String::new()).address();
        Ok(Page::read(&self.text("GET", bucket.trim_end_matches('/'), &parts, &[], &[])?))
    }
}
