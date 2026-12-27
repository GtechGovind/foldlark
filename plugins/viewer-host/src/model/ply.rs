//! PLY: its head describes how corners and areas follow, as numbers or as text.

use super::Shape;
use crate::Fail;

/// Areas with more corners are rubbish.
const MOST_CORNERS: usize = 1000;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Text,
    Little,
    Big,
}

enum Property {
    One { name: String, kind: Kind },
    List { count: Kind, kind: Kind },
}

#[derive(Clone, Copy)]
enum Kind {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

struct Element {
    name: String,
    count: usize,
    properties: Vec<Property>,
}

pub fn read(bytes: &[u8]) -> Result<Shape, Fail> {
    let (elements, way, start) = head(bytes).ok_or("damaged")?;
    let mut values = Values { bytes: &bytes[start..], way };
    let mut shape = Shape::default();
    for element in &elements {
        for _ in 0..element.count {
            let mut point = [0.; 3];
            for property in &element.properties {
                match property {
                    Property::One { name, kind } => {
                        let value = values.next(*kind).ok_or("damaged")?;
                        if let Some(at) = ["x", "y", "z"].iter().position(|known| known == name) {
                            point[at] = value as f32;
                        }
                    }
                    Property::List { count, kind } => {
                        let count = values.next(*count).ok_or("damaged")? as usize;
                        if count > MOST_CORNERS {
                            return Err("damaged");
                        }
                        let corners = (0..count).map(|_| values.next(*kind).map(|corner| corner as u32));
                        let corners: Vec<_> = corners.collect::<Option<_>>().ok_or("damaged")?;
                        if element.name == "face" && corners.len() >= 3 {
                            shape.add_area(&corners)?;
                        }
                    }
                }
            }
            if element.name == "vertex" {
                shape.add_point(point)?;
            }
        }
    }
    Ok(shape)
}

fn head(bytes: &[u8]) -> Option<(Vec<Element>, Way, usize)> {
    const END: &[u8] = b"end_header";
    let end = memchr::memmem::find(&bytes[..bytes.len().min(1 << 16)], END)? + END.len();
    let start = end + bytes[end..].iter().position(|byte| *byte == b'\n')? + 1;
    let head = std::str::from_utf8(&bytes[..end]).ok()?;
    let (mut elements, mut way) = (Vec::new(), None);
    if !head.starts_with("ply") {
        return None;
    }
    for line in head.lines() {
        match line.split_ascii_whitespace().collect::<Vec<_>>()[..] {
            ["format", name, ..] => {
                way = Some(match name {
                    "ascii" => Way::Text,
                    "binary_little_endian" => Way::Little,
                    _ => Way::Big,
                });
            }
            ["element", name, count] => {
                elements.push(Element { name: name.into(), count: count.parse().ok()?, properties: Vec::new() });
            }
            ["property", "list", count, kind, _] => {
                let list = Property::List { count: self::kind(count)?, kind: self::kind(kind)? };
                elements.last_mut()?.properties.push(list);
            }
            ["property", kind, name] => {
                elements.last_mut()?.properties.push(Property::One { name: name.into(), kind: self::kind(kind)? });
            }
            _ => {}
        }
    }
    // Elements without anything in them would be counted through for nothing.
    elements.retain(|element| !element.properties.is_empty());
    Some((elements, way?, start))
}

fn kind(name: &str) -> Option<Kind> {
    Some(match name {
        "char" | "int8" => Kind::I8,
        "uchar" | "uint8" => Kind::U8,
        "short" | "int16" => Kind::I16,
        "ushort" | "uint16" => Kind::U16,
        "int" | "int32" => Kind::I32,
        "uint" | "uint32" => Kind::U32,
        "float" | "float32" => Kind::F32,
        "double" | "float64" => Kind::F64,
        _ => return None,
    })
}

struct Values<'a> {
    bytes: &'a [u8],
    way: Way,
}

impl Values<'_> {
    fn next(&mut self, kind: Kind) -> Option<f64> {
        if self.way == Way::Text {
            let start = self.bytes.iter().position(|byte| !byte.is_ascii_whitespace())?;
            let rest = &self.bytes[start..];
            let end = rest.iter().position(u8::is_ascii_whitespace).unwrap_or(rest.len());
            self.bytes = &rest[end..];
            return std::str::from_utf8(&rest[..end]).ok()?.parse().ok();
        }
        Some(match kind {
            Kind::I8 => f64::from(i8::from_le_bytes(self.take()?)),
            Kind::U8 => f64::from(u8::from_le_bytes(self.take()?)),
            Kind::I16 => f64::from(i16::from_le_bytes(self.take()?)),
            Kind::U16 => f64::from(u16::from_le_bytes(self.take()?)),
            Kind::I32 => f64::from(i32::from_le_bytes(self.take()?)),
            Kind::U32 => f64::from(u32::from_le_bytes(self.take()?)),
            Kind::F32 => f64::from(f32::from_le_bytes(self.take()?)),
            Kind::F64 => f64::from_le_bytes(self.take()?),
        })
    }

    /// The next bytes, with the smallest first.
    fn take<const COUNT: usize>(&mut self) -> Option<[u8; COUNT]> {
        let (first, rest) = self.bytes.split_first_chunk::<COUNT>()?;
        self.bytes = rest;
        let mut bytes = *first;
        if self.way == Way::Big {
            bytes.reverse();
        }
        Some(bytes)
    }
}
