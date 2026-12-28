//! STL: triangles and nothing else, as numbers or as text.

use super::{Bytes, Shape};
use crate::Fail;

const HEAD: usize = 80;
const TRIANGLE: usize = 50;

pub fn read(bytes: &[u8]) -> Result<Shape, Fail> {
    let count = bytes.get(HEAD..).and_then(|rest| Bytes(rest).take()).map_or(0, u32::from_le_bytes) as usize;
    // Files of numbers can begin with the word for text too, so their size decides.
    let fits = count > 0 && count.checked_mul(TRIANGLE).is_some_and(|size| HEAD + 4 + size <= bytes.len());
    if fits { numbers(&bytes[HEAD + 4..], count) } else { text(bytes) }
}

fn numbers(bytes: &[u8], count: usize) -> Result<Shape, Fail> {
    let mut shape = Shape::default();
    for triangle in bytes.as_chunks::<TRIANGLE>().0.iter().take(count) {
        // The first twelve bytes say which side is outside, which many programs get wrong.
        let mut corners = Bytes(&triangle[12..]);
        let mut point = || shape.add_point(corners.point().unwrap_or_default());
        let (one, two, three) = (point()?, point()?, point()?);
        shape.add(one, two, three)?;
    }
    Ok(shape)
}

fn text(bytes: &[u8]) -> Result<Shape, Fail> {
    let text = std::str::from_utf8(bytes).map_err(|_| "damaged")?;
    let mut shape = Shape::default();
    let mut words = text.split_ascii_whitespace();
    let mut corners = Vec::new();
    while let Some(word) = words.next() {
        if word.eq_ignore_ascii_case("vertex") {
            let mut number = || words.next().and_then(|word| word.parse().ok()).ok_or("damaged");
            corners.push(shape.add_point([number()?, number()?, number()?])?);
            if let [one, two, three] = corners[..] {
                shape.add(one, two, three)?;
                corners.clear();
            }
        }
    }
    Ok(shape)
}
