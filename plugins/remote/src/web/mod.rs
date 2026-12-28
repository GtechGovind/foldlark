//! Servers that are reached as web pages are.

mod answer;
pub mod dav;
mod http;
mod login;
pub mod s3;
mod sign;
mod xml;

use backend_core::navigation::{from_name, to_name};

/// A name for an address. Only letters, digits and these four stay as they are, which is what signing wants too.
fn encode(bytes: &[u8], keeps_slash: bool) -> String {
    let mut text = String::with_capacity(bytes.len());
    for byte in bytes {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => text.push(char::from(*byte)),
            b'/' if keeps_slash => text.push('/'),
            _ => text.push_str(&format!("%{byte:02X}")),
        }
    }
    text
}

fn encode_path(path: &str) -> String {
    // A slash inside a name is not possible, because `to_name` moves it.
    encode(&from_name(path), true)
}

/// `None` when it is no address.
fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes().iter();
    while let Some(byte) = rest.next() {
        if *byte != b'%' {
            bytes.push(*byte);
            continue;
        }
        let digits = [*rest.next()?, *rest.next()?];
        let digits =
            std::str::from_utf8(&digits).ok().filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))?;
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
    }
    Some(bytes)
}

/// A name that may be shown. `None` for one that would lead somewhere else.
fn safe_name(bytes: &[u8]) -> Option<String> {
    (!matches!(bytes, b"" | b"." | b"..") && !bytes.contains(&0) && !bytes.contains(&b'/')).then(|| to_name(bytes))
}

#[cfg(test)]
#[path = "../../tests/unit/web/mod.rs"]
mod tests;
