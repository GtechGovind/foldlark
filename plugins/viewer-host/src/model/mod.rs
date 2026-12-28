//! Models in three dimensions, drawn by the processor.

mod draw;
mod gltf;
mod obj;
mod ply;
mod stl;
mod threemf;
mod xml;

use plugin_api::viewer::{Answer, View};

use crate::{Fail, Picture, stream::Input};

/// Larger ones would take seconds for each picture.
pub const MOST_TRIANGLES: usize = 5_000_000;
const MOST_BYTES: u64 = 600 << 20;

pub type Point = [f32; 3];

/// A model as its file describes it: corners, and three of them for each triangle.
#[derive(Default)]
pub struct Shape {
    pub points: Vec<Point>,
    pub triangles: Vec<[u32; 3]>,
    /// Most programs for printing say that Z is up, and those for games say Y.
    pub y_is_up: bool,
}

impl Shape {
    /// Adds an area with any number of corners, cut into triangles.
    fn add_area(&mut self, corners: &[u32]) -> Result<(), Fail> {
        for at in 2..corners.len() {
            self.add(corners[0], corners[at - 1], corners[at])?;
        }
        Ok(())
    }

    fn add(&mut self, one: u32, two: u32, three: u32) -> Result<(), Fail> {
        if self.triangles.len() >= MOST_TRIANGLES {
            return Err("too_many_triangles");
        }
        self.triangles.push([one, two, three]);
        Ok(())
    }

    fn add_point(&mut self, point: Point) -> Result<u32, Fail> {
        if self.points.len() >= MOST_TRIANGLES * 3 {
            return Err("too_many_triangles");
        }
        self.points.push(point);
        Ok(self.points.len() as u32 - 1)
    }
}

pub struct Model(draw::Ready);

impl Model {
    pub fn open(input: &Input, ending: &str) -> Result<Self, Fail> {
        let bytes = input.read_all(MOST_BYTES)?;
        let mut shape = match ending {
            "stl" => stl::read(&bytes),
            "obj" => obj::read(&bytes),
            "ply" => ply::read(&bytes),
            "glb" | "gltf" => gltf::read(&bytes),
            _ => threemf::read(&bytes),
        }?;
        // A damaged file may name corners that are not there, or places that are no numbers.
        let points = &shape.points;
        let is_good = |at: &u32| points.get(*at as usize).is_some_and(|point| point.iter().all(|it| it.is_finite()));
        shape.triangles.retain(|corners| corners.iter().all(is_good));
        if shape.triangles.is_empty() { Err("damaged") } else { Ok(Self(draw::Ready::new(shape))) }
    }

    pub fn facts(&self) -> Answer {
        Answer::Model { triangles: self.0.count() as u64 }
    }

    pub fn draw(&self, view: View, width: u32, height: u32) -> Picture {
        self.0.draw(view, width, height)
    }
}

/// Reads numbers from bytes and never beyond their end.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn take<const COUNT: usize>(&mut self) -> Option<[u8; COUNT]> {
        let (first, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*first)
    }

    fn point(&mut self) -> Option<Point> {
        Some([self.float()?, self.float()?, self.float()?])
    }

    fn float(&mut self) -> Option<f32> {
        self.take().map(f32::from_le_bytes)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/model.rs"]
mod tests;
