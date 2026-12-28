//! 3MF: a zip file with XML that names objects, their parts and where they stand.

use std::collections::HashMap;

use miniz_oxide::inflate::decompress_to_vec_with_limit;

use super::{
    Bytes, Point, Shape,
    xml::{tags, value},
};
use crate::Fail;

const MOST_XML: usize = 512 << 20;
const MOST_FILES: usize = 10_000;
const DEEPEST: u32 = 16;
const MOST_PARTS: u32 = 200_000;

/// Three rows for the directions and one for the way.
type Place = [f32; 12];

const SAME: Place = [1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.];

#[derive(Default)]
struct Object {
    points: Vec<Point>,
    triangles: Vec<[u32; 3]>,
    parts: Vec<Part>,
}

struct Part {
    of: Name,
    place: Place,
}

/// A file in the zip and a number in it.
type Name = (String, String);

pub fn read(bytes: &[u8]) -> Result<Shape, Fail> {
    let files = models(bytes).ok_or("damaged")?;
    let mut objects = HashMap::new();
    let mut standing = Vec::new();
    for (file, text) in &files {
        read_model(file, text, &mut objects, &mut standing)?;
    }
    let mut shape = Shape::default();
    let mut left = MOST_PARTS;
    for part in &standing {
        add(part, &SAME, &objects, &mut shape, &mut left, 0)?;
    }
    Ok(shape)
}

fn read_model(
    file: &str,
    text: &str,
    objects: &mut HashMap<Name, Object>,
    standing: &mut Vec<Part>,
) -> Result<(), Fail> {
    let mut object = Object::default();
    let mut name: Option<Name> = None;
    for (tag, values) in tags(text) {
        let number = |name| value(values, name).and_then(|number| number.parse::<f32>().ok()).ok_or("damaged");
        let corner = |name| value(values, name).and_then(|number| number.parse::<u32>().ok()).ok_or("damaged");
        match tag {
            "object" => {
                if let Some(name) = name.replace((file.into(), value(values, "id").ok_or("damaged")?.into())) {
                    objects.insert(name, std::mem::take(&mut object));
                }
            }
            "vertex" => object.points.push([number("x")?, number("y")?, number("z")?]),
            "triangle" => object.triangles.push([corner("v1")?, corner("v2")?, corner("v3")?]),
            "component" | "item" => {
                let place = value(values, "transform").map(|place| {
                    let numbers: Vec<_> = place.split_ascii_whitespace().filter_map(|it| it.parse().ok()).collect();
                    <Place>::try_from(numbers)
                });
                let place = place.transpose().map_err(|_| "damaged")?.unwrap_or(SAME);
                // Slicers put each object into a file of its own.
                let in_file = value(values, "p:path").map_or(file, |path| path.trim_start_matches('/'));
                let of = (in_file.to_ascii_lowercase(), value(values, "objectid").ok_or("damaged")?.into());
                let part = Part { of, place };
                if tag == "item" { standing.push(part) } else { object.parts.push(part) }
            }
            _ => {}
        }
    }
    if let Some(name) = name {
        objects.insert(name, object);
    }
    Ok(())
}

fn add(
    part: &Part,
    above: &Place,
    objects: &HashMap<Name, Object>,
    shape: &mut Shape,
    left: &mut u32,
    depth: u32,
) -> Result<(), Fail> {
    if depth > DEEPEST || *left == 0 {
        return Err("damaged");
    }
    *left -= 1;
    let Some(object) = objects.get(&part.of) else { return Ok(()) };
    let place = joined(&part.place, above);
    let first = shape.points.len() as u32;
    for point in &object.points {
        shape.add_point(moved(*point, &place))?;
    }
    for corners in &object.triangles {
        let [one, two, three] = corners.map(|corner| corner.saturating_add(first));
        shape.add(one, two, three)?;
    }
    object.parts.iter().try_for_each(|part| add(part, &place, objects, shape, left, depth + 1))
}

fn moved([x, y, z]: Point, place: &Place) -> Point {
    std::array::from_fn(|at| x * place[at] + y * place[3 + at] + z * place[6 + at] + place[9 + at])
}

/// `inner`, and then `outer`.
fn joined(inner: &Place, outer: &Place) -> Place {
    let row = |row: usize| std::array::from_fn(|at| inner[row * 3 + at]);
    let way = moved(row(3), outer);
    let turned = |from: Point| {
        let to = moved(from, outer);
        [to[0] - outer[9], to[1] - outer[10], to[2] - outer[11]]
    };
    let rows = [turned(row(0)), turned(row(1)), turned(row(2)), way];
    std::array::from_fn(|at| rows[at / 3][at % 3])
}

/// The names in small letters and the texts of all models in a zip file.
fn models(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    const LIST_END: &[u8] = b"PK\x05\x06";
    let end = memchr::memmem::rfind(bytes, LIST_END)?;
    let mut tail = Bytes(bytes.get(end + 10..)?);
    let count = u16::from_le_bytes(tail.take()?);
    let _size: [u8; 4] = tail.take()?;
    let mut at = u32::from_le_bytes(tail.take()?) as usize;
    let mut found = Vec::new();
    let mut room = MOST_XML;
    for _ in 0..usize::from(count).min(MOST_FILES) {
        let entry = bytes.get(at..)?;
        let two = |at: usize| Some(usize::from(u16::from_le_bytes(Bytes(entry.get(at..)?).take()?)));
        let four = |at: usize| Some(u32::from_le_bytes(Bytes(entry.get(at..)?).take()?) as usize);
        let (method, packed, start) = (two(10)?, four(20)?, four(42)?);
        let (name, extra, comment) = (two(28)?, two(30)?, two(32)?);
        at += 46 + name + extra + comment;
        let name = String::from_utf8_lossy(entry.get(46..46 + name)?).to_ascii_lowercase();
        if !name.ends_with(".model") {
            continue;
        }
        let head = bytes.get(start..)?;
        let skip = |at: usize| Some(usize::from(u16::from_le_bytes(Bytes(head.get(at..)?).take()?)));
        let packed = head.get(30 + skip(26)? + skip(28)?..)?.get(..packed)?;
        let text = match method {
            0 => packed.to_vec(),
            8 => decompress_to_vec_with_limit(packed, room).ok()?,
            _ => return None,
        };
        room = room.checked_sub(text.len())?;
        found.push((name, String::from_utf8(text).ok()?));
    }
    Some(found)
}
