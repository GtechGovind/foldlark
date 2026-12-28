//! WebDAV: folders on a web server, such as those of Nextcloud and of many network drives.

use std::{
    io::Read,
    sync::atomic::Ordering,
    time::{Duration, SystemTime},
};

use backend_core::{items::ItemKind, settings::Server};
use backend_system::security::secrets;
use plugin_api::remote::{Entry, codes::NEEDS_PASSWORD};

use super::{
    answer::Answer,
    decode, encode_path,
    http::{Http, Request},
    login::Login,
    safe_name,
    xml::{Part, Xml},
};
use crate::{
    session::{EXISTS, FAILED, GONE, NOT_FOUND, Problem, Sending, Session, split},
    ssh::read_full,
    stop::Stop,
    time::from_web,
};

const PIECE: usize = 64 * 1024;

const ASK: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?><propfind xmlns=\"DAV:\"><prop><resourcetype/>\
    <getcontentlength/><getlastmodified/></prop></propfind>";

pub struct Dav {
    http: Http,
    /// Where the server is, for the header that says where something goes.
    root: String,
    login: Option<Login>,
}

impl Dav {
    pub fn open(server: &Server, stop: &Stop) -> Result<Self, Problem> {
        let login = if server.user.is_empty() {
            None
        } else {
            let secret = secrets::read(&server.secret()).ok().flatten().ok_or(NEEDS_PASSWORD)?;
            Some(Login::new(server.user.clone(), secret))
        };
        let http = Http::new(&server.host, server.port(), server.is_plain)?;
        let root = if server.is_plain { "http" } else { "https" };
        let root = match server.port {
            Some(port) => format!("{root}://{}:{port}", server.host),
            None => format!("{root}://{}", server.host),
        };
        let mut dav = Self { http, root, login };
        let _during = stop.during(dav.aborter());
        // Whether it speaks WebDAV at all, and whether it lets the user in.
        let folder = crate::folder_of(server);
        if dav.look(&folder)?.is_none() {
            return Err(NOT_FOUND);
        }
        Ok(dav)
    }

    /// Sends a request without a large body, once more if the server asks who we are.
    fn ask(&mut self, verb: &str, address: &str, extra: &[(&str, String)], body: &str) -> Result<Answer, Problem> {
        loop {
            let headers = self.headers(verb, address, extra)?;
            let request = Request { verb, address, headers: &headers };
            let answer = self.http.send(&request, body.len() as u64, &mut |piece| {
                piece.extend(body.as_bytes());
                Ok(())
            })?;
            if answer.status != 401 {
                return Ok(answer);
            }
            let login = self.login.as_mut().ok_or(NEEDS_PASSWORD)?;
            if !login.learn(&answer.headers("WWW-Authenticate")) {
                return Err(super::login::REFUSED);
            }
        }
    }

    fn headers<'a>(
        &mut self,
        verb: &str,
        address: &str,
        extra: &[(&'a str, String)],
    ) -> Result<Vec<(&'a str, String)>, Problem> {
        let mut headers = extra.to_vec();
        if let Some(login) = &mut self.login
            && let Some(header) = login.header(verb, address)?
        {
            headers.push(("Authorization", header));
        }
        Ok(headers)
    }

    /// The items that the server tells about `path`, with the path of each. Every one is below `path` or is itself.
    fn find(&mut self, path: &str, depth: &str) -> Result<Vec<(String, Entry)>, Problem> {
        let address = address(path);
        let extra = [("Depth", depth.to_owned()), ("Content-Type", "application/xml; charset=utf-8".to_owned())];
        let mut answer = self.ask("PROPFIND", &address, &extra, ASK)?;
        // Many servers want a slash after a folder. This is the one move that stays at the same place.
        if (300..400).contains(&answer.status) && !path.is_empty() {
            answer = self.ask("PROPFIND", &format!("{address}/"), &extra, ASK)?;
        }
        if answer.status != 207 {
            // A web page that knows nothing of WebDAV.
            return Err(if answer.is_fine() { "not_supported" } else { answer.problem() });
        }
        Ok(read(&answer.text()?))
    }

    fn done(answer: &Answer) -> Result<(), Problem> {
        match answer.status {
            // Parts of a folder could not be done.
            207 => Err(FAILED),
            412 => Err(EXISTS),
            // The folder around it is not there.
            409 => Err(NOT_FOUND),
            _ if answer.is_fine() => Ok(()),
            _ => Err(answer.problem()),
        }
    }
}

fn address(path: &str) -> String {
    format!("/{}", encode_path(path))
}

/// Reads the answer about several items.
fn read(document: &str) -> Vec<(String, Entry)> {
    let mut found = Vec::new();
    let (mut href, mut text) = (String::new(), String::new());
    let mut entry = nothing();
    for part in Xml::new(document) {
        match part {
            Part::Start("response") => (href, entry) = (String::new(), nothing()),
            Part::Start(name) => {
                if name == "collection" {
                    entry.kind = ItemKind::Folder;
                }
                text.clear();
            }
            Part::Text(more) => text.push_str(&more),
            Part::End("href") if href.is_empty() => href = text.trim().to_owned(),
            Part::End("getcontentlength") => entry.size = text.trim().parse().unwrap_or(entry.size),
            Part::End("getlastmodified") => {
                let seconds =
                    from_web(text.trim()).map(|seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds));
                entry.modified = seconds.or(entry.modified);
            }
            Part::End("response") => {
                let mut entry = std::mem::replace(&mut entry, nothing());
                if entry.kind == ItemKind::Folder {
                    entry.size = 0;
                }
                if let Some(path) = path_of(&href) {
                    entry.name = split(&path).1.to_owned();
                    found.push((path, entry));
                }
            }
            Part::End(_) => {}
        }
    }
    found
}

fn nothing() -> Entry {
    Entry { name: String::new(), kind: ItemKind::File, size: 0, modified: None, is_link: false, mode: None }
}

/// The path of an address, which may name the server too.
fn path_of(href: &str) -> Option<String> {
    let path = match href.split_once("://") {
        Some((_, rest)) => &rest[rest.find('/')?..],
        None => href,
    };
    let names = path.split('/').filter(|name| !name.is_empty());
    let names: Option<Vec<_>> = names.map(|name| safe_name(&decode(name)?)).collect();
    Some(names?.join("/"))
}

impl Session for Dav {
    fn start(&mut self) -> Result<String, Problem> {
        Ok(String::new())
    }

    fn is_alive(&mut self) -> bool {
        // WinHTTP connects again by itself.
        true
    }

    fn list(&mut self, folder: &str, found: &mut dyn FnMut(Vec<Entry>)) -> Result<(), Problem> {
        // Some servers write the names of the way there differently, so only the number of names counts.
        let count = |path: &str| path.split('/').filter(|name| !name.is_empty()).count();
        let inside = self.find(folder, "1")?.into_iter().filter(|(path, _)| count(path) == count(folder) + 1);
        found(inside.map(|(_, entry)| entry).collect());
        Ok(())
    }

    fn look(&mut self, path: &str) -> Result<Option<Entry>, Problem> {
        match self.find(path, "0") {
            Ok(found) => {
                let mut entry = found.into_iter().next().ok_or(FAILED)?.1;
                entry.name = split(path).1.to_owned();
                Ok(Some(entry))
            }
            Err(NOT_FOUND) => Ok(None),
            Err(problem) => Err(problem),
        }
    }

    fn new_folder(&mut self, path: &str) -> Result<(), Problem> {
        let answer = self.ask("MKCOL", &format!("{}/", address(path)), &[], "")?;
        if answer.status == 405 { Err(EXISTS) } else { Self::done(&answer) }
    }

    fn removes_all(&self) -> bool {
        true
    }

    fn remove(&mut self, path: &str, kind: ItemKind) -> Result<(), Problem> {
        let end = if kind == ItemKind::Folder { "/" } else { "" };
        let answer = self.ask("DELETE", &format!("{}{end}", address(path)), &[], "")?;
        Self::done(&answer)
    }

    fn rename(&mut self, from: &str, to: &str, kind: ItemKind, replace: bool) -> Result<(), Problem> {
        let end = if kind == ItemKind::Folder { "/" } else { "" };
        let to = format!("{}{}{end}", self.root, address(to));
        let extra = [("Destination", to), ("Overwrite", if replace { "T" } else { "F" }.to_owned())];
        let answer = self.ask("MOVE", &format!("{}{end}", address(from)), &extra, "")?;
        Self::done(&answer)
    }

    fn sending(&self) -> Sending {
        Sending::AtOnce
    }

    fn read(
        &mut self,
        path: &str,
        from: u64,
        take: &mut dyn FnMut(&[u8]) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let extra = if from > 0 { vec![("Range", format!("bytes={from}-"))] } else { Vec::new() };
        let mut answer = self.ask("GET", &address(path), &extra, "")?;
        match answer.status {
            200 if from == 0 => answer.each(take),
            206 if from > 0 && starts_at(&answer, from) => answer.each(take),
            // Nothing is left to read.
            416 if from > 0 => Ok(()),
            200 | 206 => Err("cannot_go_on"),
            _ => Err(answer.problem()),
        }
    }

    fn write(&mut self, path: &str, _: u64, size: u64, input: &mut dyn Read) -> Result<(), Problem> {
        let address = address(path);
        let headers = self.headers("PUT", &address, &[])?;
        let request = Request { verb: "PUT", address: &address, headers: &headers };
        let answer = self.http.send(&request, size, &mut |piece| {
            piece.resize(PIECE, 0);
            let read = read_full(input, piece).map_err(|error| crate::here::problem(&error))?;
            piece.truncate(read);
            Ok(())
        })?;
        if answer.status == 401
            && let Some(login) = &mut self.login
        {
            // Its number was too old. The next try has the new one.
            return Err(if login.learn(&answer.headers("WWW-Authenticate")) { GONE } else { super::login::REFUSED });
        }
        Self::done(&answer)
    }

    fn aborter(&self) -> Box<dyn Fn() + Send> {
        let stopper = self.http.stopper();
        Box::new(move || stopper.store(true, Ordering::SeqCst))
    }
}

/// Whether these really are the bytes that were asked for.
pub fn starts_at(answer: &Answer, from: u64) -> bool {
    let range = answer.header("Content-Range").unwrap_or_default();
    range.trim_start_matches("bytes ").split('-').next().and_then(|start| start.trim().parse().ok()) == Some(from)
}

#[cfg(test)]
#[path = "../../tests/unit/web/dav.rs"]
mod tests;
