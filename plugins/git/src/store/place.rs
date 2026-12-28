//! Finds the repository around a folder, without trusting what it says about other places.

use std::{
    fs, io,
    io::Read,
    path::{Component, Path, PathBuf, Prefix},
};

use backend_system::security::hash::Kind;
use plugin_api::git::NO_REPOSITORY;

use super::{Problem, UNKNOWN};

/// Settings and lists of rules are never larger than this.
const SMALL: u64 = 4 << 20;

#[derive(Clone, Debug)]
pub struct Repository {
    /// The folder that holds `.git`.
    pub root: PathBuf,
    /// Git's own files for this folder.
    pub own: PathBuf,
    /// What several working folders share. The same as `own` for most.
    pub shared: PathBuf,
    pub hash: Kind,
}

impl Repository {
    /// The closest repository around `folder`, which must be a real path from [`fs::canonicalize`].
    pub fn around(folder: &Path) -> Result<Self, Problem> {
        for root in folder.ancestors() {
            let git = root.join(".git");
            let Ok(data) = fs::symlink_metadata(&git) else { continue };
            // A link could lead anywhere.
            let own = if data.is_dir() { Some(git) } else { data.is_file().then(|| pointed(&git, root)).flatten() };
            let Some(own) = own.filter(|own| own.join("HEAD").is_file()) else { continue };
            return Self::open(root, own);
        }
        Err(NO_REPOSITORY)
    }

    fn open(root: &Path, own: PathBuf) -> Result<Self, Problem> {
        let shared = match read_small(&own.join("commondir")) {
            Ok(text) => beside(&own, text.trim(), root).ok_or(UNKNOWN)?,
            Err(_) => own.clone(),
        };
        let settings = read_small(&shared.join("config")).unwrap_or_default();
        let value = |name| setting(&settings, "extensions", name);
        let hash = match value("objectformat").as_deref() {
            None | Some("sha1") => Kind::Sha1,
            Some("sha256") => Kind::Sha256,
            Some(_) => return Err(UNKNOWN),
        };
        if value("refstorage").is_some_and(|kind| kind != "files") {
            return Err(UNKNOWN);
        }
        Ok(Self { root: root.to_owned(), own, shared, hash })
    }
}

/// Where a `.git` file leads, as submodules and second working folders have it.
fn pointed(file: &Path, root: &Path) -> Option<PathBuf> {
    let text = read_small(file).ok()?;
    beside(root, text.strip_prefix("gitdir:")?.trim(), root)
}

/// `path` as seen from `from`, but only on the drive or share of `root`.
///
/// Otherwise a downloaded folder could make Windows sign in to a server of its author.
pub fn beside(from: &Path, path: &str, root: &Path) -> Option<PathBuf> {
    let path = from.join(path.replace('/', "\\"));
    let place = |path: &Path| match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter.to_ascii_uppercase().to_string()),
            Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                Some(format!("{}\\{}", server.to_string_lossy(), share.to_string_lossy()).to_lowercase())
            }
            _ => None,
        },
        _ => None,
    };
    if path.is_absolute() && place(&path).is_some() && place(&path) == place(root) { Some(clean(&path)) } else { None }
}

/// Works out `..`, which means nothing in a path that starts with `\\?\`.
fn clean(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => _ = clean.pop(),
            Component::CurDir => {}
            part => clean.push(part),
        }
    }
    clean
}

/// A small text file that is not a link.
pub fn read_small(path: &Path) -> io::Result<String> {
    let data = fs::symlink_metadata(path)?;
    if !data.is_file() || data.len() > SMALL {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(SMALL).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The last value of `name` in the part `[section]` of a settings file of Git.
pub fn setting(text: &str, section: &str, name: &str) -> Option<String> {
    let mut is_here = false;
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if let Some(title) = line.strip_prefix('[') {
            is_here = title.split(']').next().is_some_and(|title| title.trim().eq_ignore_ascii_case(section));
        } else if let (true, Some((key, value))) = (is_here, line.split_once('='))
            && key.trim().eq_ignore_ascii_case(name)
        {
            let value = value.trim();
            let quoted = value.strip_prefix('"').and_then(|value| value.split('"').next());
            let plain = value.split([';', '#']).next().unwrap_or_default().trim_end();
            found = Some(quoted.unwrap_or(plain).replace("\\\\", "\\"));
        }
    }
    found
}

#[cfg(test)]
#[path = "../../tests/unit/store/place.rs"]
mod tests;
