//! Large files in pieces. The server shows the file only when all of them are there, and keeps those of an upload
//! that was cut off, so that only the missing ones are sent again.

use std::{
    collections::HashMap,
    io::Read,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use backend_system::security::hash::{Kind, hash, hex};

use super::{
    super::{
        encode,
        xml::{Part, Xml, escape, texts},
    },
    Place, S3,
};
use crate::{
    session::{FAILED, Problem},
    ssh::read_full,
};

/// Smaller files go in one request. Amazon wants at least five megabytes for each piece.
const PIECE: u64 = 8 << 20;
/// Amazon allows this many.
const MOST_PIECES: u64 = 10_000;
/// More cannot be copied in one request.
const LARGEST_COPY: u64 = 5 << 30;
const COPY_PIECE: u64 = 1 << 30;

/// Uploads that this program began, by server, bucket and name. Only these are ever taken away.
static OWN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

fn own() -> MutexGuard<'static, HashMap<String, String>> {
    OWN.lock().unwrap_or_else(PoisonError::into_inner)
}

impl S3 {
    fn own_name(&self, place: &Place) -> String {
        format!("{}{}", self.signer.host, place.address())
    }

    pub fn send_file(&self, place: &Place, size: u64, input: &mut dyn Read) -> Result<(), Problem> {
        let piece_size = PIECE.max(size.div_ceil(MOST_PIECES).next_multiple_of(1 << 20));
        let mut next = |left: u64| {
            let mut piece = vec![0; left.min(piece_size) as usize];
            let read = read_full(input, &mut piece).map_err(|error| crate::here::problem(&error))?;
            if read == piece.len() { Ok(piece) } else { Err("changed_meanwhile") }
        };
        if size <= PIECE {
            return self.text("PUT", &place.address(), &[], &[], &next(size)?).map(drop);
        }
        let (upload, there) = self.begin(place)?;
        let (mut done, mut left) = (Vec::new(), size);
        while left > 0 {
            let piece = next(left)?;
            left -= piece.len() as u64;
            let number = done.len() as u32 + 1;
            let sum = hash(Kind::Md5, &piece).map(|sum| hex(&sum)).map_err(|_| FAILED)?;
            // The server has it already when the sums are the same.
            let mark = match there.get(&number).filter(|mark| mark.trim_matches('"') == sum) {
                Some(mark) => mark.clone(),
                None => self.piece(place, &upload, number, &[], &piece)?.ok_or(FAILED)?,
            };
            done.push(mark);
        }
        self.complete(place, &upload, &done)
    }

    /// An upload that was cut off, with the sums of its pieces, or a new one.
    fn begin(&self, place: &Place) -> Result<(String, HashMap<u32, String>), Problem> {
        let known = own().get(&self.own_name(place)).cloned();
        // Some servers cannot tell, and some users may not ask. Then it starts anew.
        let known = known.or_else(|| self.cut_off(place).ok().flatten());
        if let Some(upload) = known
            && let Ok(there) = self.pieces(place, &upload)
        {
            own().insert(self.own_name(place), upload.clone());
            return Ok((upload, there));
        }
        let text = self.text("POST", &place.address(), &[("uploads", "")], &[], &[])?;
        let upload = texts(&text, "UploadId").into_iter().next().ok_or(FAILED)?;
        own().insert(self.own_name(place), upload.clone());
        Ok((upload, HashMap::new()))
    }

    fn cut_off(&self, place: &Place) -> Result<Option<String>, Problem> {
        let bucket = place.with(String::new()).address();
        let parts = [("uploads", ""), ("prefix", &*place.key)];
        let text = self.text("GET", bucket.trim_end_matches('/'), &parts, &[], &[])?;
        let mut uploads = texts(&text, "Key").into_iter().zip(texts(&text, "UploadId"));
        Ok(uploads.rfind(|(key, _)| *key == place.key).map(|(_, upload)| upload))
    }

    fn pieces(&self, place: &Place, upload: &str) -> Result<HashMap<u32, String>, Problem> {
        let mut all = HashMap::new();
        let mut after = "0".to_owned();
        loop {
            let parts = [("uploadId", upload), ("part-number-marker", &after)];
            let text = self.text("GET", &place.address(), &parts, &[], &[])?;
            let (mut number, mut mark, mut inside) = (0, String::new(), String::new());
            for part in Xml::new(&text) {
                match part {
                    Part::Start(_) => inside.clear(),
                    Part::Text(more) => inside.push_str(&more),
                    Part::End("PartNumber") => number = inside.trim().parse().unwrap_or_default(),
                    Part::End("ETag") => mark = inside.trim().to_owned(),
                    Part::End("Part") => _ = all.insert(number, std::mem::take(&mut mark)),
                    Part::End(_) => {}
                }
            }
            let next = texts(&text, "NextPartNumberMarker").into_iter().next();
            let has_more = texts(&text, "IsTruncated").first().is_some_and(|more| more == "true");
            match next.filter(|next| has_more && *next != after) {
                Some(next) => after = next,
                None => return Ok(all),
            }
        }
    }

    /// Sends one piece and gives its mark.
    fn piece(
        &self,
        place: &Place,
        upload: &str,
        number: u32,
        headers: &[(&str, String)],
        body: &[u8],
    ) -> Result<Option<String>, Problem> {
        let number = number.to_string();
        let parts = [("partNumber", &*number), ("uploadId", upload)];
        let answer = self.ask("PUT", &place.address(), &parts, headers, body)?;
        if !answer.is_fine() {
            return Err(super::problem(answer));
        }
        let mark = answer.header("ETag");
        // A copied piece has its mark in the text.
        Ok(texts(&answer.text()?, "ETag").into_iter().next().or(mark))
    }

    fn complete(&self, place: &Place, upload: &str, marks: &[String]) -> Result<(), Problem> {
        let mut body = "<CompleteMultipartUpload xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">".to_owned();
        for (at, mark) in marks.iter().enumerate() {
            let (number, mark) = (at + 1, escape(mark));
            body += &format!("<Part><PartNumber>{number}</PartNumber><ETag>{mark}</ETag></Part>");
        }
        body += "</CompleteMultipartUpload>";
        self.text("POST", &place.address(), &[("uploadId", upload)], &[], body.as_bytes())?;
        own().remove(&self.own_name(place));
        Ok(())
    }

    pub fn forget_own(&self, place: &Place) {
        let upload = own().remove(&self.own_name(place));
        if let Some(upload) = upload {
            // The server's own rules clean up what cannot be taken away now.
            let _ = self.text("DELETE", &place.address(), &[("uploadId", &upload)], &[], &[]);
        }
    }

    /// Copies a file on the server itself.
    pub fn copy(&self, from: &Place, to: &Place, size: u64) -> Result<(), Problem> {
        let bucket = encode(from.bucket.as_bytes(), false);
        let source = ("x-amz-copy-source", format!("/{bucket}/{}", encode(from.key.as_bytes(), true)));
        if size <= LARGEST_COPY {
            return self.text("PUT", &to.address(), &[], &[source], &[]).map(drop);
        }
        let text = self.text("POST", &to.address(), &[("uploads", "")], &[], &[])?;
        let upload = texts(&text, "UploadId").into_iter().next().ok_or(FAILED)?;
        own().insert(self.own_name(to), upload.clone());
        let mut marks = Vec::new();
        for start in (0..size).step_by(COPY_PIECE as usize) {
            let end = size.min(start + COPY_PIECE) - 1;
            let headers = [source.clone(), ("x-amz-copy-source-range", format!("bytes={start}-{end}"))];
            let mark = self.piece(to, &upload, marks.len() as u32 + 1, &headers, &[]);
            match mark.and_then(|mark| mark.ok_or(FAILED)) {
                Ok(mark) => marks.push(mark),
                Err(problem) => {
                    self.forget_own(to);
                    return Err(problem);
                }
            }
        }
        self.complete(to, &upload, &marks)
    }
}
