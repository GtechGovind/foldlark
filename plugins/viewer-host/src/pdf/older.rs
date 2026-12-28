//! Windows does not know the newest way to protect a PDF file with a password. It differs from the one before only
//! in how the password is checked, so with the right password the file can be written in the older way.

use super::{
    crypt::{Crypt, aes, sha256},
    object::{Dict, Reader},
};

/// Bytes that must not stand in a text without a sign before them.
const SPECIAL: [u8; 4] = *b"()\\\r";

/// Which bytes to change, each with its place. All keep their length, so nothing else in the file moves.
/// `None` when the password is wrong.
pub fn changes(bytes: &[u8], facts: &Dict, password: &str) -> Option<Vec<(usize, Vec<u8>)>> {
    let crypt = Crypt::new(facts, &[], password)?;
    let find = |name: &str, near: usize| {
        let wanted = facts.get(name)?;
        let word = format!("/{name}");
        let places = memchr::memmem::find_iter(bytes, word.as_bytes()).filter_map(|at| {
            let start = at + word.len();
            let mut reader = Reader::new(bytes, start);
            (reader.next().as_ref() == Some(wanted)).then_some((start, reader.at))
        });
        places.min_by_key(|(start, _)| start.abs_diff(near))
    };
    let proof = find("U", 0)?;
    let password = &password.as_bytes()[..password.len().min(127)];
    let make = |act: &dyn Fn(Vec<u8>) -> Option<Vec<u8>>| {
        // Another salt changes all bytes, and more than half of them give none of the special ones.
        (0..10_000).find_map(|number| {
            let salt = format!("{number:08}").into_bytes();
            let made = act(sha256(&[password, &salt].concat()))?;
            (!made.iter().any(|byte| SPECIAL.contains(byte))).then_some((salt, made))
        })
    };
    let (check, hash) = make(&Some)?;
    let (salt, hidden) = make(&|hash| aes(&hash, &[0; 16], &crypt.key, true))?;
    let text = |parts: &[&[u8]]| [b"(", &parts.concat()[..], b")"].concat();
    let changes = [
        (find("R", proof.0)?, b" 5".to_vec()),
        (proof, text(&[&hash, &check, &salt])),
        (find("UE", proof.0)?, text(&[&hidden])),
    ];
    let fitted = changes.into_iter().map(|((start, end), mut new)| {
        // Spaces mean nothing here.
        (new.len() <= end - start).then(|| {
            new.resize(end - start, b' ');
            (start, new)
        })
    });
    fitted.collect()
}
