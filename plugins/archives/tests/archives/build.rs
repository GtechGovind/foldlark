//! Makes archives byte by byte, also such as no honest program would write.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use plugin_api::archives::{Added, Done, Entry, How, Part, Question, Source};

/// A folder of its own for each test, removed afterwards.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("undofold-archives-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub fn file(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    pub fn empty(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir(&path).unwrap();
        path
    }

    /// Everything in here by its name, with the content of files.
    pub fn all(&self) -> BTreeMap<String, String> {
        all(&self.0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn all(folder: &Path) -> BTreeMap<String, String> {
    let (mut found, mut waiting) = (BTreeMap::new(), vec![folder.to_owned()]);
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(folder).unwrap().to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                found.insert(name + "/", String::new());
                waiting.push(path);
            } else {
                found.insert(name, String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned());
            }
        }
    }
    found
}

/// Answer, and what came before it.
pub struct Told {
    pub answer: Result<Done, &'static str>,
    pub entries: Vec<Entry>,
    pub left_out: Vec<(String, String)>,
}

pub fn ask(question: Question) -> Told {
    let parts = RefCell::new((Vec::new(), Vec::new()));
    let answer = plugin_archives::answer(question, &|part| {
        match part {
            Part::Entries(entries) => parts.borrow_mut().0.extend(entries),
            Part::LeftOut { name, code } => parts.borrow_mut().1.push((name, code)),
            Part::Progress(now) => {
                assert!(now.bytes_done <= now.bytes_total, "{now:?}");
            }
        }
        true
    });
    let (entries, left_out) = parts.into_inner();
    Told { answer, entries, left_out }
}

pub fn list(archive: &Path) -> Told {
    ask(Question::List { archive: archive.into() })
}

pub fn unpack(archive: &Path, to: &Path) -> Told {
    ask(Question::Unpack {
        archive: archive.into(),
        only: None,
        inside: String::new(),
        to: to.into(),
        password: None,
        allow_large: false,
    })
}

pub fn pack(items: &[(&Path, &str)], to: &Path, how: How) -> Told {
    let items = items.iter().map(|(from, to)| Added { from: Source::Disk((*from).into()), to: (*to).into() });
    ask(Question::Pack { items: items.collect(), to: to.into(), how })
}

/// Pairs of kind and name, and the content or the target of a link.
pub fn tar(entries: &[(u8, &str, &str)]) -> Vec<u8> {
    let mut archive = Vec::new();
    for (kind, name, content) in entries {
        let is_link = matches!(kind, b'1' | b'2');
        let mut header = [0_u8; 512];
        let mut put = |at: usize, text: &str| header[at..at + text.len()].copy_from_slice(text.as_bytes());
        put(0, name);
        put(100, "0000644");
        put(108, "0000000");
        put(116, "0000000");
        put(124, &format!("{:011o}", if is_link { 0 } else { content.len() }));
        put(136, "14000000000");
        put(148, "        ");
        put(156, std::str::from_utf8(&[*kind]).unwrap());
        put(157, if is_link { content } else { "" });
        put(257, "ustar\u{0}00");
        let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
        header[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        archive.extend(header);
        if !is_link {
            archive.extend(content.as_bytes());
            archive.resize(archive.len().next_multiple_of(512), 0);
        }
    }
    archive.resize(archive.len() + 1024, 0);
    archive
}

/// Names as the bytes that go into the file, not packed. `says` is the size that is claimed.
pub fn zip(entries: &[(&[u8], &str, Option<u32>)]) -> Vec<u8> {
    let (mut archive, mut index) = (Vec::new(), Vec::new());
    for (name, content, says) in entries {
        let place = archive.len() as u32;
        let mut shared = Vec::new();
        shared.extend([20, 0, 0, 0, 0, 0, 0, 0, 33, 88]);
        shared.extend(crc(content.as_bytes()).to_le_bytes());
        shared.extend((content.len() as u32).to_le_bytes());
        shared.extend(says.unwrap_or(content.len() as u32).to_le_bytes());
        shared.extend((name.len() as u16).to_le_bytes());
        shared.extend([0, 0]);
        archive.extend(b"PK\x03\x04");
        archive.extend(&shared);
        archive.extend(*name);
        archive.extend(content.as_bytes());
        index.extend(b"PK\x01\x02\x14\x00");
        index.extend(&shared);
        index.extend([0; 10]);
        index.extend(place.to_le_bytes());
        index.extend(*name);
    }
    let (start, count) = (archive.len() as u32, (entries.len() as u16).to_le_bytes());
    archive.extend(&index);
    archive.extend(b"PK\x05\x06\0\0\0\0");
    archive.extend(count);
    archive.extend(count);
    archive.extend((index.len() as u32).to_le_bytes());
    archive.extend(start.to_le_bytes());
    archive.extend([0, 0]);
    archive
}

/// One file, not packed, in the newer kind of rar. No program on this PC can make one.
pub fn rar(name: &str, content: &str) -> Vec<u8> {
    let mut archive = b"Rar!\x1a\x07\x01\x00".to_vec();
    let mut header = |body: Vec<u8>| {
        let with_size = [vec![body.len() as u8], body].concat();
        archive.extend(crc(&with_size).to_le_bytes());
        archive.extend(with_size);
    };
    header(vec![1, 0, 0]);
    let mut file = vec![2, 2, content.len() as u8, 4, content.len() as u8, 0x20];
    file.extend(crc(content.as_bytes()).to_le_bytes());
    file.extend([0, 0, name.len() as u8]);
    file.extend(name.as_bytes());
    header(file);
    archive.extend(content.as_bytes());
    let end = [3, 5, 0, 0];
    archive.extend(crc(&end).to_le_bytes());
    archive.extend(end);
    archive
}

pub fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg()))
    })
}
