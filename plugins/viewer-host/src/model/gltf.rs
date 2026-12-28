//! glTF: a description in JSON, and the numbers behind it.

use serde_json::Value;

use super::{Bytes, Point, Shape};
use crate::Fail;

/// Four columns, as glTF writes a place.
type Matrix = [f32; 16];

const SAME: Matrix = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
const DEEPEST: u32 = 32;
/// More parts than any real model has.
const MOST_PARTS: u32 = 200_000;

pub fn read(bytes: &[u8]) -> Result<Shape, Fail> {
    let (json, attached) = if bytes.starts_with(b"glTF") { chunks(bytes).ok_or("damaged")? } else { (bytes, None) };
    let all: Value = serde_json::from_slice(json).map_err(|_| "damaged")?;
    let mut buffers = Vec::new();
    for buffer in list(&all, "buffers") {
        buffers.push(match buffer["uri"].as_str() {
            None => attached.unwrap_or_default().to_vec(),
            Some(inside) if inside.starts_with("data:") => {
                base64(inside.split_once("base64,").ok_or("damaged")?.1.as_bytes())
            }
            // The app hands over one file only.
            Some(_) => return Err("needs_other_files"),
        });
    }
    let mut reader = Reader { all: &all, buffers, shape: Shape { y_is_up: true, ..Default::default() }, parts: 0 };
    let scene = &all["scenes"][all["scene"].as_u64().unwrap_or(0) as usize];
    if scene.is_null() {
        for mesh in list(&all, "meshes") {
            reader.mesh(mesh, &SAME)?;
        }
    }
    for node in list(scene, "nodes") {
        reader.node(node, &SAME, 0)?;
    }
    Ok(reader.shape)
}

/// The JSON and the numbers of a file that holds both.
fn chunks(bytes: &[u8]) -> Option<(&[u8], Option<&[u8]>)> {
    let chunk = |bytes: &'_ [u8]| -> Option<(usize, [u8; 4])> {
        let mut head = Bytes(bytes);
        Some((u32::from_le_bytes(head.take()?) as usize, head.take()?))
    };
    let json = bytes.get(12..)?;
    let (size, kind) = chunk(json)?;
    let (json, rest) = json.get(8..)?.split_at_checked(size).filter(|_| kind == *b"JSON")?;
    let numbers = chunk(rest).filter(|(_, kind)| kind == b"BIN\0").and_then(|(size, _)| rest.get(8..8 + size));
    Some((json, numbers))
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value[name].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn number(value: &Value, name: &str) -> usize {
    value[name].as_u64().map_or(0, |number| number as usize)
}

struct Reader<'a> {
    all: &'a Value,
    buffers: Vec<Vec<u8>>,
    shape: Shape,
    parts: u32,
}

impl Reader<'_> {
    fn node(&mut self, at: &Value, above: &Matrix, depth: u32) -> Result<(), Fail> {
        self.parts += 1;
        if depth > DEEPEST || self.parts > MOST_PARTS {
            return Err("damaged");
        }
        let all = self.all;
        let node = &all["nodes"][at.as_u64().ok_or("damaged")? as usize];
        let place = joined(above, &place(node));
        if let Some(mesh) = node["mesh"].as_u64() {
            self.mesh(&all["meshes"][mesh as usize], &place)?;
        }
        list(node, "children").iter().try_for_each(|child| self.node(child, &place, depth + 1))
    }

    fn mesh(&mut self, mesh: &Value, place: &Matrix) -> Result<(), Fail> {
        for part in list(mesh, "primitives") {
            let mode = part["mode"].as_u64().unwrap_or(4);
            // Points and lines have no area.
            if !(4..=6).contains(&mode) {
                continue;
            }
            if !part["extensions"]["KHR_draco_mesh_compression"].is_null() {
                return Err("model_not_supported");
            }
            let first = self.shape.points.len() as u32;
            let points = part["attributes"]["POSITION"].as_u64().ok_or("damaged")?;
            let points = self.numbers(points as usize, |bytes| bytes.point())?;
            let count = points.len() as u32;
            for point in points {
                self.shape.add_point(moved(place, point))?;
            }
            let corners = match part["indices"].as_u64() {
                Some(indices) => self.corners(indices as usize)?,
                None => (0..count).collect(),
            };
            let corner = |at: usize| corners[at].saturating_add(first);
            let mut add = |one, two, three| self.shape.add(corner(one), corner(two), corner(three));
            match mode {
                4 => (0..corners.len() / 3).try_for_each(|at| add(at * 3, at * 3 + 1, at * 3 + 2))?,
                5 => (2..corners.len()).try_for_each(|at| add(at - 2, at - 1, at))?,
                _ => (2..corners.len()).try_for_each(|at| add(0, at - 1, at))?,
            }
        }
        Ok(())
    }

    fn corners(&self, at: usize) -> Result<Vec<u32>, Fail> {
        match number(&self.all["accessors"][at], "componentType") {
            5121 => self.numbers(at, |bytes| bytes.take().map(|[byte]| byte.into())),
            5123 => self.numbers(at, |bytes| bytes.take().map(|two| u16::from_le_bytes(two).into())),
            5125 => self.numbers(at, |bytes| bytes.take().map(u32::from_le_bytes)),
            _ => Err("damaged"),
        }
    }

    /// The values of one list. `read` takes one of them.
    fn numbers<T>(&self, at: usize, read: impl Fn(&mut Bytes) -> Option<T>) -> Result<Vec<T>, Fail> {
        let accessor = &self.all["accessors"][at];
        let view = &self.all["bufferViews"][accessor["bufferView"].as_u64().ok_or("model_not_supported")? as usize];
        if !accessor["sparse"].is_null() || !view["extensions"].is_null() {
            return Err("model_not_supported");
        }
        let buffer = self.buffers.get(number(view, "buffer")).ok_or("damaged")?;
        let start = number(view, "byteOffset").checked_add(number(accessor, "byteOffset")).ok_or("damaged")?;
        let mut bytes = Bytes(buffer.get(start..).ok_or("damaged")?);
        let step = number(view, "byteStride");
        let count = number(accessor, "count").min(bytes.0.len());
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            let before = bytes.0;
            values.push(read(&mut bytes).ok_or("damaged")?);
            if step > 0 {
                bytes.0 = before.get(step..).unwrap_or_default();
            }
        }
        Ok(values)
    }
}

/// Where a part is: as a matrix, or as a way, a turn and a size.
fn place(node: &Value) -> Matrix {
    let numbers = |name: &str, usual: &[f32]| -> Vec<f32> {
        let given: Vec<f32> = list(node, name).iter().filter_map(|it| Some(it.as_f64()? as f32)).collect();
        if given.len() == usual.len() { given } else { usual.to_vec() }
    };
    if let Ok(matrix) = <Matrix>::try_from(numbers("matrix", &SAME))
        && !node["matrix"].is_null()
    {
        return matrix;
    }
    let (way, turn, size) =
        (numbers("translation", &[0.; 3]), numbers("rotation", &[0., 0., 0., 1.]), numbers("scale", &[1.; 3]));
    let (x, y, z, w) = (turn[0], turn[1], turn[2], turn[3]);
    let columns = [
        [1. - 2. * (y * y + z * z), 2. * (x * y + z * w), 2. * (x * z - y * w)],
        [2. * (x * y - z * w), 1. - 2. * (x * x + z * z), 2. * (y * z + x * w)],
        [2. * (x * z + y * w), 2. * (y * z - x * w), 1. - 2. * (x * x + y * y)],
    ];
    let mut matrix = SAME;
    for (column, numbers) in columns.iter().enumerate() {
        for (row, number) in numbers.iter().enumerate() {
            matrix[column * 4 + row] = number * size[column];
        }
    }
    matrix[12..15].copy_from_slice(&way);
    matrix
}

fn joined(outer: &Matrix, inner: &Matrix) -> Matrix {
    std::array::from_fn(|at| (0..4).map(|step| outer[step * 4 + at % 4] * inner[at / 4 * 4 + step]).sum())
}

fn moved(matrix: &Matrix, [x, y, z]: Point) -> Point {
    std::array::from_fn(|row| matrix[row] * x + matrix[4 + row] * y + matrix[8 + row] * z + matrix[12 + row])
}

fn base64(text: &[u8]) -> Vec<u8> {
    let (mut bytes, mut held, mut bits) = (Vec::with_capacity(text.len() / 4 * 3), 0_u32, 0);
    for letter in text {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    bytes
}
