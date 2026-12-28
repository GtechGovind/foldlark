//! S3, as Amazon and many others offer it. It has no folders: a folder is the part of names before a slash, or a
//! name that ends with one. The top shows the buckets.

mod listing;
mod pieces;

use std::{io::Read, sync::atomic::Ordering};

use backend_core::{items::ItemKind, navigation::from_name, settings::Server};
use backend_system::security::secrets;
use plugin_api::remote::{Entry, codes::NEEDS_PASSWORD};

use super::{
    answer::Answer,
    dav::starts_at,
    encode,
    http::{Http, Request},
    sign::{Signer, ToSign, query},
    xml::texts,
};
use crate::{
    session::{DENIED, EXISTS, FAILED, GONE, NOT_FOUND, Problem, Sending, Session, split},
    stop::Stop,
    time::{from_web, seconds_now},
};
use listing::folder_entry;

type Query<'a> = [(&'a str, &'a str)];

pub struct S3 {
    http: Http,
    signer: Signer,
}

/// A bucket and a name in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    bucket: String,
    key: String,
}

impl Place {
    /// `None` for the top, where the buckets are.
    fn new(path: &str) -> Result<Option<Self>, Problem> {
        // Amazon's names are always Unicode.
        let path = String::from_utf8(from_name(path)).map_err(|_| crate::session::BAD_NAME)?;
        let (bucket, key) = path.split_once('/').unwrap_or((&path, ""));
        Ok((!bucket.is_empty()).then(|| Self { bucket: bucket.to_owned(), key: key.to_owned() }))
    }

    /// One that must be inside a bucket.
    fn inside(path: &str) -> Result<Self, Problem> {
        Self::new(path)?.filter(|place| !place.key.is_empty()).ok_or("only_in_buckets")
    }

    fn address(&self) -> String {
        format!("/{}/{}", encode(self.bucket.as_bytes(), false), encode(self.key.as_bytes(), true))
    }

    fn with(&self, key: String) -> Self {
        Self { bucket: self.bucket.clone(), key }
    }

    fn as_folder(&self) -> Self {
        self.with(if self.key.is_empty() { String::new() } else { format!("{}/", self.key) })
    }
}

impl S3 {
    pub fn open(server: &Server, stop: &Stop) -> Result<Self, Problem> {
        let secret = secrets::read(&server.secret()).ok().flatten().ok_or(NEEDS_PASSWORD)?;
        let host = match server.port {
            Some(port) if port != if server.is_plain { 80 } else { 443 } => format!("{}:{port}", server.host),
            _ => server.host.clone(),
        };
        let region = if server.region.is_empty() { "us-east-1" } else { &server.region };
        let signer = Signer { key: server.user.clone(), secret, region: region.to_owned(), host };
        let s3 = Self { http: Http::new(&server.host, server.port(), server.is_plain)?, signer };
        let _during = stop.during(s3.aborter());
        // Whether it lets the user in.
        match Place::new(&crate::folder_of(server))? {
            None => drop(s3.buckets()?),
            Some(place) => drop(s3.page(&place.as_folder(), Some("/"), None, 1)?),
        }
        Ok(s3)
    }

    fn ask(
        &self,
        verb: &str,
        address: &str,
        parts: &Query,
        headers: &[(&str, String)],
        body: &[u8],
    ) -> Result<Answer, Problem> {
        let signed =
            self.signer.headers(&ToSign { verb, path: address, query: parts, headers, body }, seconds_now())?;
        let whole = if parts.is_empty() { address.to_owned() } else { format!("{address}?{}", query(parts)) };
        let mut rest = body;
        self.http.send(&Request { verb, address: &whole, headers: &signed }, body.len() as u64, &mut |piece| {
            let (now, later) = rest.split_at(rest.len().min(64 * 1024));
            piece.extend(now);
            rest = later;
            Ok(())
        })
    }

    /// The text of an answer that must be fine.
    fn text(
        &self,
        verb: &str,
        address: &str,
        parts: &Query,
        headers: &[(&str, String)],
        body: &[u8],
    ) -> Result<String, Problem> {
        let answer = self.ask(verb, address, parts, headers, body)?;
        if !answer.is_fine() {
            return Err(problem(answer));
        }
        let text = answer.text()?;
        // Long work can fail after the server has said that all is fine.
        if text.contains("<Error>") { Err(meaning(&text).unwrap_or(FAILED)) } else { Ok(text) }
    }

    fn head(&self, place: &Place) -> Result<Option<Entry>, Problem> {
        let answer = self.ask("HEAD", &place.address(), &[], &[], &[])?;
        match answer.status {
            404 => Ok(None),
            200 => {
                let size = answer.header("Content-Length").and_then(|size| size.parse().ok());
                let modified = answer.header("Last-Modified").and_then(|date| from_web(&date));
                Ok(Some(listing::file_entry(String::new(), size.unwrap_or_default(), modified)))
            }
            // This answer has no text that would say more.
            400 => Err("wrong_region"),
            _ => Err(problem(answer)),
        }
    }

    /// Every name that begins with this one.
    fn below(&self, folder: &Place) -> Result<Vec<listing::Object>, Problem> {
        let mut all = Vec::new();
        let mut next = None;
        loop {
            let page = self.page(folder, None, next.as_deref(), 1000)?;
            all.extend(page.objects);
            next = page.next;
            if next.is_none() {
                return Ok(all);
            }
        }
    }
}

fn problem(answer: Answer) -> Problem {
    let usual = match answer.status {
        // Amazon says 403 for a wrong key too, but then the text says so.
        403 => DENIED,
        300..=399 => "wrong_region",
        500 => GONE,
        _ => answer.problem(),
    };
    answer.text().ok().and_then(|text| meaning(&text)).unwrap_or(usual)
}

fn meaning(text: &str) -> Option<Problem> {
    Some(match texts(text, "Code").first()?.as_str() {
        "NoSuchKey" | "NoSuchBucket" | "NoSuchUpload" => NOT_FOUND,
        "InvalidAccessKeyId" | "SignatureDoesNotMatch" => super::login::REFUSED,
        "RequestTimeTooSkewed" => "wrong_clock",
        "AccessDenied" => DENIED,
        "AuthorizationHeaderMalformed" | "PermanentRedirect" | "IllegalLocationConstraintException" => "wrong_region",
        "SlowDown" | "InternalError" | "ServiceUnavailable" | "RequestTimeout" => GONE,
        "InvalidObjectState" => "archived",
        _ => return None,
    })
}

impl Session for S3 {
    fn start(&mut self) -> Result<String, Problem> {
        Ok(String::new())
    }

    fn is_alive(&mut self) -> bool {
        // WinHTTP connects again by itself.
        true
    }

    fn list(&mut self, folder: &str, found: &mut dyn FnMut(Vec<Entry>)) -> Result<(), Problem> {
        let Some(place) = Place::new(folder)? else {
            found(self.buckets()?);
            return Ok(());
        };
        let place = place.as_folder();
        let mut next: Option<String> = None;
        loop {
            // A folder without anything is no error: the last file in it may just be gone.
            let page = self.page(&place, Some("/"), next.as_deref(), 1000)?;
            found(page.entries(&place.key));
            next = page.next;
            if next.is_none() {
                return Ok(());
            }
        }
    }

    fn look(&mut self, path: &str) -> Result<Option<Entry>, Problem> {
        let name = split(path).1;
        let Some(place) = Place::new(path)? else { return Ok(Some(folder_entry(String::new()))) };
        if place.key.is_empty() {
            let answer = self.ask("HEAD", &place.address(), &[], &[], &[])?;
            return match answer.status {
                404 => Ok(None),
                200 => Ok(Some(folder_entry(name.to_owned()))),
                _ => Err(problem(answer)),
            };
        }
        if let Some(file) = self.head(&place)? {
            return Ok(Some(Entry { name: name.to_owned(), ..file }));
        }
        let page = self.page(&place.as_folder(), None, None, 1)?;
        Ok((!page.objects.is_empty()).then(|| folder_entry(name.to_owned())))
    }

    fn new_folder(&mut self, path: &str) -> Result<(), Problem> {
        let place = Place::inside(path)?;
        if self.look(path)?.is_some() {
            return Err(EXISTS);
        }
        self.text("PUT", &place.as_folder().address(), &[], &[], &[]).map(drop)
    }

    fn remove(&mut self, path: &str, kind: ItemKind) -> Result<(), Problem> {
        let place = Place::inside(path)?;
        let place = if kind == ItemKind::Folder { place.as_folder() } else { place };
        self.text("DELETE", &place.address(), &[], &[], &[]).map(drop)
    }

    fn rename(&mut self, from: &str, to: &str, kind: ItemKind, replace: bool) -> Result<(), Problem> {
        let (old, new) = (Place::inside(from)?, Place::inside(to)?);
        if !replace && self.look(to)?.is_some() {
            return Err(EXISTS);
        }
        if kind == ItemKind::File {
            let size = self.head(&old)?.ok_or(NOT_FOUND)?.size;
            self.copy(&old, &new, size)?;
            return self.text("DELETE", &old.address(), &[], &[], &[]).map(drop);
        }
        // All of it is copied before anything goes, so a stop in between loses nothing.
        let (old, new) = (old.as_folder(), new.as_folder());
        let all = self.below(&old)?;
        for object in &all {
            let rest = object.key.strip_prefix(&old.key).ok_or(FAILED)?;
            self.copy(&old.with(object.key.clone()), &new.with(format!("{}{rest}", new.key)), object.size)?;
        }
        for object in &all {
            self.text("DELETE", &old.with(object.key.clone()).address(), &[], &[], &[])?;
        }
        Ok(())
    }

    fn sending(&self) -> Sending {
        Sending::Whole
    }

    fn read(
        &mut self,
        path: &str,
        from: u64,
        take: &mut dyn FnMut(&[u8]) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let place = Place::inside(path)?;
        let range = if from > 0 { vec![("range", format!("bytes={from}-"))] } else { Vec::new() };
        let mut answer = self.ask("GET", &place.address(), &[], &range, &[])?;
        match answer.status {
            200 if from == 0 => answer.each(take),
            206 if from > 0 && starts_at(&answer, from) => answer.each(take),
            416 if from > 0 => Ok(()),
            200 | 206 => Err("cannot_go_on"),
            _ => Err(problem(answer)),
        }
    }

    fn write(&mut self, path: &str, _: u64, size: u64, input: &mut dyn Read) -> Result<(), Problem> {
        self.send_file(&Place::inside(path)?, size, input)
    }

    fn forget_pieces(&mut self, path: &str) {
        if let Ok(place) = Place::inside(path) {
            self.forget_own(&place);
        }
    }

    fn aborter(&self) -> Box<dyn Fn() + Send> {
        let stopper = self.http.stopper();
        Box::new(move || stopper.store(true, Ordering::SeqCst))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/web/s3.rs"]
mod tests;
