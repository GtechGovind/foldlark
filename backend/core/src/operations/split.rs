//! The names of the parts of a split file: `film.mp4.001`, `film.mp4.002` and so on, as other programs write them too.

/// The ending has three digits.
const MOST_PARTS: u64 = 999;

/// The name of a part. The first one has the number 1.
pub fn part_name(whole: &str, number: u64) -> String {
    format!("{whole}.{number:03}")
}

/// The name of the whole file, when `part` is the first part of one.
pub fn whole_name(part: &str) -> Option<&str> {
    part.strip_suffix(".001").filter(|name| !name.is_empty())
}

/// The number of a part of `whole`.
pub fn part_number(whole: &str, part: &str) -> Option<u64> {
    let digits = part.get(whole.len()..)?.strip_prefix('.')?;
    let is_part = part.get(..whole.len())?.eq_ignore_ascii_case(whole)
        && digits.len() == 3
        && digits.bytes().all(|digit| digit.is_ascii_digit());
    if is_part { digits.parse().ok() } else { None }
}

/// How many parts a file of `size` bytes has.
pub fn count_parts(size: u64, part: u64) -> Result<u64, &'static str> {
    match size.div_ceil(part.max(1)) {
        0 | 1 => Err("too_small"),
        count if count > MOST_PARTS => Err("too_many_parts"),
        count => Ok(count),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/split.rs"]
mod tests;
