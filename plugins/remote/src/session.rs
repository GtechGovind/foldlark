//! What every kind of server can do.

use std::io::Read;

use backend_core::{
    items::ItemKind,
    settings::{Server, ServerKind},
};
use plugin_api::remote::Entry;

use crate::{ftp, ssh, stop::Stop, web};

/// A short fixed code of what went wrong.
pub type Problem = &'static str;

pub const GONE: Problem = plugin_api::remote::codes::GONE;
pub const FAILED: Problem = "failed";
pub const NOT_FOUND: Problem = "not_found";
pub const EXISTS: Problem = "already_exists";
pub const DENIED: Problem = "access_denied";
pub const CANCELLED: Problem = "cancelled";
pub const FULL: Problem = "disk_full";
pub const BAD_NAME: Problem = "bad_name";

/// How a file is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sending {
    /// Piece by piece, so one that was cut off can go on. So many bytes at its end may have holes.
    GoesOn { unsure: u64 },
    /// In one request. One that was cut off starts again.
    AtOnce,
    /// The server itself shows the file only when all of it is there, and knows the pieces it has.
    Whole,
}

/// A signed-in connection. Paths are as in `plugin_api::remote`.
pub trait Session: Send {
    /// The folder to open when the user named none.
    fn start(&mut self) -> Result<String, Problem>;

    /// Whether it still works after some time without use.
    fn is_alive(&mut self) -> bool;

    fn list(&mut self, folder: &str, found: &mut dyn FnMut(Vec<Entry>)) -> Result<(), Problem>;

    fn look(&mut self, path: &str) -> Result<Option<Entry>, Problem>;

    /// Fails when something has this name.
    fn new_folder(&mut self, path: &str) -> Result<(), Problem>;

    /// Whether removing a folder takes everything inside too.
    fn removes_all(&self) -> bool {
        false
    }

    /// A file or an empty folder. A link goes, and not what it points to.
    fn remove(&mut self, path: &str, kind: ItemKind) -> Result<(), Problem>;

    /// Without `replace` it fails when something has the new name.
    fn rename(&mut self, from: &str, to: &str, kind: ItemKind, replace: bool) -> Result<(), Problem>;

    fn sending(&self) -> Sending;

    /// Gives the file from the byte `from` on.
    fn read(
        &mut self,
        path: &str,
        from: u64,
        take: &mut dyn FnMut(&[u8]) -> Result<(), Problem>,
    ) -> Result<(), Problem>;

    /// Writes what `input` has from the byte `from` on, up to `size`. Before `from`, the server has it already.
    fn write(&mut self, path: &str, from: u64, size: u64, input: &mut dyn Read) -> Result<(), Problem>;

    /// Forgets pieces that the server keeps of a file that was not finished.
    fn forget_pieces(&mut self, _path: &str) {}

    /// Sets when the file was changed, in seconds. Many servers cannot, and the file is good without.
    fn set_modified(&mut self, _path: &str, _seconds: u64) {}

    /// False when something was left half done, so that nobody else can go on with it.
    fn is_usable(&self) -> bool {
        true
    }

    /// Ends whatever the session waits for. It is of no use afterwards.
    fn aborter(&self) -> Box<dyn Fn() + Send>;
}

/// Connects and signs in.
pub fn open(server: &Server, stop: &Stop) -> Result<Box<dyn Session>, Problem> {
    if !server.is_usable() {
        return Err("bad_address");
    }
    Ok(match server.kind {
        ServerKind::Sftp => Box::new(ssh::open(server, stop)?),
        ServerKind::Ftp => Box::new(ftp::Ftp::open(server, stop)?),
        ServerKind::WebDav => Box::new(web::dav::Dav::open(server, stop)?),
        ServerKind::S3 => Box::new(web::s3::S3::open(server, stop)?),
    })
}

/// The last name of a path, and the folder it is in.
pub fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

pub fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_owned() } else { format!("{folder}/{name}") }
}
