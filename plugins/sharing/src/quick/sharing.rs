//! The messages about the files themselves. They travel inside the connection as small payloads.
//!
//! Source: google/nearby (Apache 2.0), sharing/proto/wire_format.proto.

use std::path::Path;

use super::proto::{Message, Out};
use crate::files::Code;

const INTRODUCTION: u64 = 1;
const RESPONSE: u64 = 2;
const KEY_ENCRYPTION: u64 = 3;
const KEY_RESULT: u64 = 4;
const CANCEL: u64 = 6;

#[derive(Debug, PartialEq, Eq)]
pub enum Sharing {
    Introduction(Vec<Item>),
    Response(Answer),
    /// Devices of one account know each other by this. We have no account, and answer that we do not know.
    KeyEncryption,
    KeyResult,
    Cancel,
    Other,
}

/// A file, or a text such as a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub payload: u64,
    pub name: String,
    pub size: u64,
    pub is_file: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Accept = 1,
    Reject = 2,
    NoRoom = 3,
    Unsupported = 4,
    TooLate = 5,
}

impl Answer {
    /// Why the other side did not take the files.
    pub fn code(self) -> Option<Code> {
        match self {
            Self::Accept => None,
            Self::Reject => Some("refused"),
            Self::NoRoom => Some("disk_full_there"),
            Self::Unsupported => Some("not_supported_there"),
            Self::TooLate => Some("no_answer"),
        }
    }
}

impl Sharing {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let frame = Message::read(bytes)?.message(2)?;
        Some(match frame.number(1)? {
            INTRODUCTION => Self::Introduction(introduced(&frame.message(2)?)?),
            RESPONSE => Self::Response(match frame.message(3)?.number(1)? {
                1 => Answer::Accept,
                3 => Answer::NoRoom,
                4 => Answer::Unsupported,
                5 => Answer::TooLate,
                _ => Answer::Reject,
            }),
            KEY_ENCRYPTION => Self::KeyEncryption,
            KEY_RESULT => Self::KeyResult,
            CANCEL => Self::Cancel,
            _ => Self::Other,
        })
    }
}

fn introduced(all: &Message) -> Option<Vec<Item>> {
    let mut items = Vec::new();
    for file in all.every(1) {
        let file = Message::read(file)?;
        let name = file.text(1).unwrap_or_default().into();
        items.push(Item { payload: file.number(3)?, name, size: size(file.number(4))?, is_file: true });
    }
    for text in all.every(2) {
        let text = Message::read(text)?;
        let title = text.text(2).unwrap_or_default();
        items.push(Item {
            payload: text.number(4)?,
            name: format!("{title}.txt"),
            size: size(text.number(5))?,
            is_file: false,
        });
    }
    Some(items)
}

/// A negative number would become very large.
fn size(number: Option<u64>) -> Option<u64> {
    number.or(Some(0)).filter(|size| *size <= i64::MAX as u64)
}

fn frame(kind: u64, field: u64, body: Out) -> Vec<u8> {
    Out::new().number(1, 1).bytes(2, Out::new().number(1, kind).bytes(field, body)).done()
}

pub fn introduction(items: &[Item]) -> Vec<u8> {
    let body = items.iter().fold(Out::new(), |body, item| {
        let (kind, mime) = kind(&item.name);
        let file = Out::new().bytes(1, &item.name).number(2, kind).number(3, item.payload).number(4, item.size);
        body.bytes(1, file.bytes(5, mime).number(6, item.payload))
    });
    frame(INTRODUCTION, 2, body.number(6, 1).number(8, 1))
}

pub fn response(answer: Answer) -> Vec<u8> {
    frame(RESPONSE, 3, Out::new().number(1, answer as u64))
}

/// `noise` stands where devices of one account would prove who they are.
pub fn key_encryption(noise: &[u8; 78]) -> Vec<u8> {
    frame(KEY_ENCRYPTION, 4, Out::new().bytes(1, &noise[..72]).bytes(2, &noise[72..]))
}

pub fn key_result() -> Vec<u8> {
    const UNABLE: u64 = 3;
    frame(KEY_RESULT, 5, Out::new().number(1, UNABLE))
}

pub fn cancel() -> Vec<u8> {
    Out::new().number(1, 1).bytes(2, Out::new().number(1, CANCEL)).done()
}

/// The phone sorts by this: photos go to the photos. Everything it does not know goes to the downloads.
fn kind(name: &str) -> (u64, &'static str) {
    let ending = Path::new(name).extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    match ending.as_str() {
        "jpg" | "jpeg" => (1, "image/jpeg"),
        "png" => (1, "image/png"),
        "gif" => (1, "image/gif"),
        "webp" => (1, "image/webp"),
        "heic" => (1, "image/heic"),
        "bmp" => (1, "image/bmp"),
        "mp4" | "m4v" => (2, "video/mp4"),
        "mov" => (2, "video/quicktime"),
        "mkv" => (2, "video/x-matroska"),
        "webm" => (2, "video/webm"),
        "apk" => (3, "application/vnd.android.package-archive"),
        "mp3" => (4, "audio/mpeg"),
        "m4a" => (4, "audio/mp4"),
        "wav" => (4, "audio/x-wav"),
        "flac" => (4, "audio/flac"),
        "ogg" => (4, "audio/ogg"),
        "pdf" => (5, "application/pdf"),
        "txt" => (5, "text/plain"),
        "zip" => (0, "application/zip"),
        _ => (0, "application/octet-stream"),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/quick/sharing.rs"]
mod tests;
