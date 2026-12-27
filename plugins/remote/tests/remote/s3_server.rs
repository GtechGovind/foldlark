//! A small S3 server that keeps everything in memory. It checks every signature by itself.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
};

use backend_system::security::hash::{Kind, hash, hex, sign};

use crate::{
    http_server::{Request, Response, decode, ranged, serve, status},
    support::{SECRET, USER, slow_down},
};

#[derive(Default)]
pub struct S3Server {
    /// By bucket and name.
    pub files: Mutex<BTreeMap<String, Vec<u8>>>,
    pub uploads: Mutex<BTreeMap<String, Upload>>,
    /// Breaks the connection of this piece once.
    pub cut_piece: AtomicUsize,
    /// How many pieces arrived.
    pub pieces: AtomicUsize,
    pub is_slow: AtomicBool,
}

pub struct Upload {
    file: String,
    pieces: BTreeMap<u32, Vec<u8>>,
}

fn error(number: u16, code: &str) -> Response {
    Response { body: format!("<Error><Code>{code}</Code></Error>").into_bytes(), ..status(number) }
}

fn mark(bytes: &[u8]) -> String {
    format!("\"{}\"", hex(&hash(Kind::Md5, bytes).unwrap()))
}

impl S3Server {
    pub fn start() -> (Arc<Self>, u16) {
        let own = Arc::new(Self::default());
        let (answers, takes) = (own.clone(), own.clone());
        let takes = move |request: &Request, _| {
            slow_down(takes.is_slow.load(SeqCst));
            let cut = takes.cut_piece.load(SeqCst);
            let is_cut = cut > 0 && request.address.contains(&format!("partNumber={cut}&"));
            if is_cut {
                takes.cut_piece.store(0, SeqCst);
            }
            !is_cut
        };
        let port = serve(move |request| answers.answer(request), takes);
        (own, port)
    }

    pub fn names(&self) -> Vec<String> {
        self.files.lock().unwrap().keys().cloned().collect()
    }

    fn answer(&self, request: &Request) -> Response {
        if let Err(code) = check(request) {
            return error(403, code);
        }
        let (path, query) = request.address.split_once('?').unwrap_or((&request.address, ""));
        let path = decode(path.trim_start_matches('/'));
        let query: BTreeMap<String, String> = query
            .split('&')
            .filter_map(|part| part.split_once('='))
            .map(|(name, value)| (decode(name), decode(value)))
            .collect();
        let asked = |name: &str| query.get(name).map(|value| &**value);
        if path.is_empty() {
            let text = "<R><Owner><DisplayName>x</DisplayName></Owner><Buckets><Bucket><Name>bucket</Name></Bucket></Buckets></R>";
            return Response { body: text.into(), ..status(200) };
        }
        let (bucket, key) = path.split_once('/').unwrap_or((&path, ""));
        if bucket != "bucket" {
            return error(404, "NoSuchBucket");
        }
        if key.is_empty() {
            return match (&*request.verb, asked("uploads")) {
                ("HEAD", _) => status(200),
                ("GET", Some(_)) => self.list_uploads(),
                ("GET", None) => self.list(
                    asked("prefix").unwrap(),
                    asked("delimiter"),
                    asked("continuation-token"),
                    asked("max-keys").unwrap(),
                ),
                _ => error(400, "NotNow"),
            };
        }
        let source = request.header("x-amz-copy-source").map(|source| decode(source.trim_start_matches('/')));
        let mut files = self.files.lock().unwrap();
        let fine = |text: String| Response { body: text.into_bytes(), ..status(200) };
        match (&*request.verb, asked("uploadId")) {
            ("POST", None) => {
                let mut uploads = self.uploads.lock().unwrap();
                let id = format!("id+{}", uploads.len());
                uploads.insert(id.clone(), Upload { file: path, pieces: BTreeMap::new() });
                fine(format!("<R><UploadId>{id}</UploadId></R>"))
            }
            ("PUT", Some(id)) => {
                self.pieces.fetch_add(1, SeqCst);
                let number = asked("partNumber").unwrap().parse().unwrap();
                let etag = ("ETag", mark(&request.body));
                self.uploads.lock().unwrap().get_mut(id).unwrap().pieces.insert(number, request.body.clone());
                Response { headers: vec![etag], ..status(200) }
            }
            ("GET", Some(id)) => {
                let uploads = self.uploads.lock().unwrap();
                let Some(upload) = uploads.get(id) else { return error(404, "NoSuchUpload") };
                let pieces = upload.pieces.iter().map(|(number, bytes)| {
                    format!(
                        "<Part><PartNumber>{number}</PartNumber><ETag>{}</ETag></Part>",
                        mark(bytes).replace('"', "&quot;")
                    )
                });
                fine(format!("<R><IsTruncated>false</IsTruncated>{}</R>", pieces.collect::<String>()))
            }
            ("POST", Some(id)) => {
                let upload = self.uploads.lock().unwrap().remove(id).unwrap();
                let text = String::from_utf8(request.body.clone()).unwrap();
                for (number, bytes) in &upload.pieces {
                    assert!(
                        text.contains(&format!("<PartNumber>{number}</PartNumber><ETag>{}</ETag>", mark(bytes))),
                        "{text}"
                    );
                }
                files.insert(path, upload.pieces.into_values().flatten().collect());
                fine("<R/>".into())
            }
            ("DELETE", Some(id)) => {
                self.uploads.lock().unwrap().remove(id);
                status(204)
            }
            ("PUT", None) => {
                let bytes = source.map_or_else(|| request.body.clone(), |source| files[&source].clone());
                files.insert(path, bytes);
                fine("<R><ETag>\"x\"</ETag></R>".into())
            }
            ("DELETE", None) => {
                files.remove(&path);
                status(204)
            }
            (verb, None) => match files.get(&path) {
                Some(bytes) if verb == "HEAD" => {
                    let size = ("Content-Length", bytes.len().to_string());
                    Response {
                        headers: vec![size, ("Last-Modified", "Thu, 29 Feb 2024 12:30:15 GMT".into())],
                        ..status(200)
                    }
                }
                Some(bytes) => Response { is_slow: self.is_slow.load(SeqCst), ..ranged(request, bytes) },
                None => error(404, "NoSuchKey"),
            },
            _ => status(501),
        }
    }

    fn list_uploads(&self) -> Response {
        let uploads = self.uploads.lock().unwrap();
        let lines = uploads.iter().map(|(id, upload)| {
            let key = upload.file.split_once('/').unwrap().1;
            format!("<Upload><Key>{key}</Key><UploadId>{id}</UploadId></Upload>")
        });
        Response { body: format!("<R>{}</R>", lines.collect::<String>()).into_bytes(), ..status(200) }
    }

    /// Three names at a time, so that lists have several pages.
    fn list(&self, prefix: &str, until: Option<&str>, after: Option<&str>, most: &str) -> Response {
        let encode = |name: &str| name.bytes().map(|byte| format!("%{byte:02X}")).collect::<String>();
        let mut shown: BTreeMap<String, String> = BTreeMap::new();
        for (path, bytes) in self.files.lock().unwrap().iter() {
            let key = path.split_once('/').unwrap().1;
            let Some(rest) = key.strip_prefix(prefix) else { continue };
            match until.and_then(|until| rest.find(until)) {
                Some(end) => {
                    let folder = format!("{prefix}{}", &rest[..=end]);
                    let line = format!("<CommonPrefixes><Prefix>{}</Prefix></CommonPrefixes>", encode(&folder));
                    shown.insert(folder, line);
                }
                None => {
                    let line = format!("<Contents><Key>{}</Key><Size>{}</Size></Contents>", encode(key), bytes.len());
                    shown.insert(key.to_owned(), line);
                }
            }
        }
        let most = most.parse::<usize>().unwrap().min(3);
        let rest: Vec<_> = shown.into_iter().filter(|(name, _)| after.is_none_or(|after| &**name > after)).collect();
        let next = if rest.len() > most {
            format!("<NextContinuationToken>{}</NextContinuationToken>", rest[most - 1].0)
        } else {
            String::new()
        };
        let lines: String = rest.into_iter().take(most).map(|(_, line)| line).collect();
        Response { body: format!("<R><Prefix>x</Prefix>{lines}{next}</R>").into_bytes(), ..status(200) }
    }
}

/// Signs what arrived once more, as Amazon describes it.
fn check(request: &Request) -> Result<(), &'static str> {
    let header = |name: &str| request.header(name).unwrap_or_default();
    let words = header("authorization").strip_prefix("AWS4-HMAC-SHA256 ").ok_or("AccessDenied")?;
    let fact = |name: &str| words.split(", ").find_map(|part| part.strip_prefix(name)).unwrap();
    let (key, scope) = fact("Credential=").split_once('/').unwrap();
    if key != USER {
        return Err("InvalidAccessKeyId");
    }
    let sum = |bytes: &[u8]| hex(&hash(Kind::Sha256, bytes).unwrap());
    if header("x-amz-content-sha256") != sum(&request.body) {
        return Err("BadDigest");
    }
    let (path, query) = request.address.split_once('?').unwrap_or((&request.address, ""));
    let mut parts: Vec<_> = query.split('&').collect();
    parts.sort_unstable();
    let names = fact("SignedHeaders=");
    let lines: String = names.split(';').map(|name| format!("{name}:{}\n", header(name))).collect();
    for name in
        request.headers.iter().map(|(name, _)| name).filter(|name| name.starts_with("x-amz-") || *name == "host")
    {
        assert!(names.split(';').any(|own| own == name), "{name} is not signed");
    }
    let whole = format!("{}\n{path}\n{}\n{lines}\n{names}\n{}", request.verb, parts.join("&"), sum(&request.body));
    let text = format!("AWS4-HMAC-SHA256\n{}\n{scope}\n{}", header("x-amz-date"), sum(whole.as_bytes()));
    let start = format!("AWS4{SECRET}").into_bytes();
    let key = scope.split('/').fold(start, |key, part| sign(&key, part.as_bytes()).unwrap());
    if hex(&sign(&key, text.as_bytes()).unwrap()) == fact("Signature=") { Ok(()) } else { Err("SignatureDoesNotMatch") }
}
