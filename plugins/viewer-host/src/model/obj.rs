//! OBJ: a text with corners and areas.

use super::Shape;
use crate::Fail;

pub fn read(bytes: &[u8]) -> Result<Shape, Fail> {
    // The same ending is used for the unfinished parts of programs, which are full of zeros.
    if bytes.iter().take(1024).any(|byte| *byte == 0) {
        return Err("no_preview");
    }
    let mut shape = Shape { y_is_up: true, ..Default::default() };
    let mut corners = Vec::new();
    for line in bytes.split(|byte| *byte == b'\n') {
        let Ok(line) = std::str::from_utf8(line) else { continue };
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("v") => {
                let mut number = || words.next().and_then(|word| word.parse().ok()).ok_or("damaged");
                shape.add_point([number()?, number()?, number()?])?;
            }
            Some("f") => {
                corners.clear();
                for word in words {
                    // Such as `12/3/4`, of which only the corner matters. Numbers below zero count from the end.
                    let number: i64 = word.split('/').next().and_then(|word| word.parse().ok()).ok_or("damaged")?;
                    let at = if number < 0 { shape.points.len() as i64 + number } else { number - 1 };
                    corners.push(u32::try_from(at).map_err(|_| "damaged")?);
                }
                shape.add_area(&corners)?;
            }
            _ => {}
        }
    }
    Ok(shape)
}
