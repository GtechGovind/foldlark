//! What the other tests look at.

use super::*;

#[derive(Debug)]
pub struct State {
    pub pixels: (i32, i32),
    /// Blue of the first pixel.
    pub blue: u8,
    pub zoom: f32,
    pub moved: Point<Pixels>,
}

impl PictureView {
    pub fn state(&self) -> Option<State> {
        let image = self.image.as_ref()?;
        let pixels = image.size(0);
        let blue = image.as_bytes(0)?[0];
        Some(State { pixels: (pixels.width.into(), pixels.height.into()), blue, zoom: self.zoom, moved: self.moved })
    }
}
