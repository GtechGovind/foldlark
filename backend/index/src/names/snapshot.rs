//! Saves a drive's names to one file and loads them again, so search is ready at the start.
//!
//! The file is the lists from memory, one after the other, behind a short head with a checksum.
//! Anything that does not fit is refused, and the caller scans again.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::FileExt,
    },
    path::Path,
};

use crate::{drive::journal::Position, names::Names};

const MAGIC: u64 = u64::from_le_bytes(*b"NAMEIDX\0");
/// Change this number whenever the lists or the way names are written change.
const VERSION: u64 = 2;
const HEAD: usize = 10;
/// Read and checked in pieces of this size, so that each is still in the processor's cache.
const PIECE: usize = 4 << 20;

/// Up to where the names are known to be right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    /// Every change before this place in Windows' list is in the names.
    pub until: Position,
    /// When the whole drive was read last, in seconds since 1970.
    pub scanned: u32,
}

/// Why a saved copy could not be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapshotError {
    Unreadable,
    OldVersion,
    Damaged,
}

impl SnapshotError {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unreadable => "unreadable",
            Self::OldVersion => "old_version",
            Self::Damaged => "damaged",
        }
    }
}

impl From<io::Error> for SnapshotError {
    fn from(_: io::Error) -> Self {
        Self::Unreadable
    }
}

/// The file for a drive. The name is a number, so it does not show the path.
pub fn file_name(root: &Path) -> String {
    format!("{:016x}.names", sum(root.as_os_str().as_encoded_bytes()))
}

/// Writes next to the old copy and then swaps, so a crash leaves one good copy. Returns its size.
pub fn save(names: &Names, known: Option<Known>, path: &Path) -> io::Result<u64> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let extra = extra(names);
    let lists = lists(names);
    let (list, next, scanned) =
        known.map_or((0, 0, 0), |known| (known.until.list, known.until.next.cast_unsigned(), known.scanned.into()));
    let mut head = [
        MAGIC,
        VERSION,
        names.parents.len() as u64,
        names.block.text.len() as u64,
        extra.len() as u64,
        names.removed as u64,
        list,
        next,
        scanned,
        0,
    ];
    let all = || lists.iter().copied().chain([extra.as_slice()]);
    head[HEAD - 1] = total(&head, all().flat_map(|list| list.chunks(PIECE).map(sum)).collect());
    let size = size_of_val(&head) + all().map(<[u8]>::len).sum::<usize>();

    let new = path.with_extension("new");
    let written = File::create(&new).and_then(|mut file| {
        file.write_all(bytes(&head))?;
        lists.iter().try_for_each(|list| file.write_all(list))?;
        file.write_all(&extra)
    });
    let swapped = written.and_then(|()| fs::rename(&new, path));
    if swapped.is_err() {
        // A half copy after a full disk is of no use. If it cannot be removed, the next save replaces it.
        let _ = fs::remove_file(&new);
    }
    swapped.map(|()| size as u64)
}

/// Loads a saved copy, or says why it must be thrown away.
pub fn load(path: &Path) -> Result<(Names, Option<Known>), SnapshotError> {
    let file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut head = [0_u64; HEAD];
    if length < size_of_val(&head) as u64 {
        return Err(SnapshotError::Damaged);
    }
    read_exact(&file, bytes_mut(&mut head), 0)?;
    let [magic, version, count, text, extra_length, removed, list, next, scanned, wanted] = head;
    if magic != MAGIC {
        return Err(SnapshotError::Damaged);
    }
    if version != VERSION {
        return Err(SnapshotError::OldVersion);
    }
    // Each entry has five numbers of four bytes and two of one. Checked before any memory is taken.
    let expected = u128::from(count) * 22 + u128::from(text) + u128::from(text.div_ceil(64)) * 8;
    if expected + u128::from(extra_length) + size_of_val(&head) as u128 != u128::from(length)
        || count == 0
        || removed >= count
    {
        return Err(SnapshotError::Damaged);
    }

    let (count, text) = (count as usize, text as usize);
    let mut names = Names::empty();
    names.block.text = vec![0; text];
    names.block.capitals = vec![0; text.div_ceil(64)];
    names.block.starts = vec![0; count];
    names.parents = vec![0; count];
    names.next = vec![0; count];
    names.sizes = vec![0; count];
    names.modified = vec![0; count];
    names.flags = vec![0; count];
    names.depths = vec![0; count];
    names.removed = removed as usize;
    let mut extra = vec![0; extra_length as usize];

    let mut at = size_of_val(&head) as u64;
    let mut sums = Vec::new();
    for list in lists_mut(&mut names).into_iter().chain([extra.as_mut_slice()]) {
        for piece in list.chunks_mut(PIECE) {
            read_exact(&file, piece, at)?;
            at += piece.len() as u64;
            sums.push(sum(piece));
        }
    }
    head[HEAD - 1] = 0;
    if total(&head, sums) != wanted || add_extra(&mut names, &extra).is_none() {
        return Err(SnapshotError::Damaged);
    }
    let scanned = u32::try_from(scanned).unwrap_or(0);
    let until = Position { list, next: next.cast_signed() };
    Ok((names, (scanned != 0).then_some(Known { until, scanned })))
}

fn lists(names: &Names) -> [&[u8]; 9] {
    let block = &names.block;
    [
        &block.text,
        bytes(&block.capitals),
        bytes(&block.starts),
        bytes(&names.parents),
        bytes(&names.next),
        bytes(&names.sizes),
        bytes(&names.modified),
        &names.flags,
        &names.depths,
    ]
}

/// The same lists in the same order, to be filled.
fn lists_mut(names: &mut Names) -> [&mut [u8]; 9] {
    let block = &mut names.block;
    [
        &mut block.text,
        bytes_mut(&mut block.capitals),
        bytes_mut(&mut block.starts),
        bytes_mut(&mut names.parents),
        bytes_mut(&mut names.next),
        bytes_mut(&mut names.sizes),
        bytes_mut(&mut names.modified),
        &mut names.flags,
        &mut names.depths,
    ]
}

/// The few large sizes and odd names: how many, then each one with its number.
fn extra(names: &Names) -> Vec<u8> {
    let mut out = (names.large_sizes.len() as u32).to_le_bytes().to_vec();
    for (id, size) in &names.large_sizes {
        out.extend(id.to_le_bytes());
        out.extend(size.to_le_bytes());
    }
    for (id, name) in &names.block.odd {
        let units: Vec<u16> = name.encode_wide().collect();
        out.extend(id.to_le_bytes());
        out.extend((units.len() as u32).to_le_bytes());
        out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    }
    out
}

fn add_extra(names: &mut Names, mut rest: &[u8]) -> Option<()> {
    for _ in 0..number(&mut rest)? {
        let (id, low, high) = (number(&mut rest)?, number(&mut rest)?, number(&mut rest)?);
        names.large_sizes.insert(id, u64::from(high) << 32 | u64::from(low));
    }
    while !rest.is_empty() {
        let (id, length) = (number(&mut rest)?, number(&mut rest)?);
        let (name, after) = rest.split_at_checked(length as usize * 2)?;
        let units: Vec<u16> = name.as_chunks().0.iter().map(|two| u16::from_le_bytes(*two)).collect();
        names.block.odd.insert(id, OsString::from_wide(&units));
        rest = after;
    }
    Some(())
}

fn number(rest: &mut &[u8]) -> Option<u32> {
    let (first, after) = rest.split_first_chunk()?;
    *rest = after;
    Some(u32::from_le_bytes(*first))
}

fn total(head: &[u64; HEAD], mut sums: Vec<u64>) -> u64 {
    sums.extend(head);
    sum(bytes(&sums))
}

/// A quick checksum that finds damage. It is not meant to stop someone who forges a file.
fn sum(piece: &[u8]) -> u64 {
    const ODD: u64 = 0x9E37_79B9_7F4A_7C15;
    let mix = |sum: u64, word: u64| (sum ^ word).wrapping_mul(ODD).rotate_left(29);
    let (words, rest) = piece.as_chunks::<8>();
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    let sum = words.iter().fold(piece.len() as u64, |sum, word| mix(sum, u64::from_le_bytes(*word)));
    mix(sum, u64::from_le_bytes(last))
}

fn read_exact(file: &File, mut into: &mut [u8], mut at: u64) -> io::Result<()> {
    while !into.is_empty() {
        let read = file.seek_read(into, at)?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        at += read as u64;
        into = &mut into[read..];
    }
    Ok(())
}

/// Numbers that may be seen as plain bytes.
trait Plain {}
impl Plain for u32 {}
impl Plain for u64 {}

fn bytes<T: Plain>(list: &[T]) -> &[u8] {
    // SAFETY: only u32 and u64 are allowed. They have no gaps, and bytes need no alignment.
    unsafe { std::slice::from_raw_parts(list.as_ptr().cast(), size_of_val(list)) }
}

fn bytes_mut<T: Plain>(list: &mut [T]) -> &mut [u8] {
    // SAFETY: as in `bytes`, and every pattern of bits is a valid u32 or u64.
    unsafe { std::slice::from_raw_parts_mut(list.as_mut_ptr().cast(), size_of_val(list)) }
}
