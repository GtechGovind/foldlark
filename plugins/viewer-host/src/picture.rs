//! Pixels on their way to the app.

/// Larger pictures than any screen shows.
const LARGEST_SIDE: u32 = 16_384;
const MOST_POINTS: f64 = (48 << 20) as f64;

/// 4 bytes for each point: blue, green, red and alpha.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Picture {
    /// Turned to the right by this many quarters.
    pub fn turned(self, quarters: u8) -> Self {
        let Self { width, height, pixels } = self;
        let points = pixels.as_chunks::<4>().0;
        let (wide, high) = (width as usize, height as usize);
        let turned = |all: &mut dyn Iterator<Item = usize>| all.flat_map(|at| points[at]).collect();
        match quarters {
            1 => {
                let mut all = (0..wide).flat_map(|x| (0..high).rev().map(move |y| y * wide + x));
                Self { width: height, height: width, pixels: turned(&mut all) }
            }
            2 => Self { width, height, pixels: turned(&mut (0..wide * high).rev()) },
            3 => {
                let mut all = (0..wide).rev().flat_map(|x| (0..high).map(move |y| y * wide + x));
                Self { width: height, height: width, pixels: turned(&mut all) }
            }
            _ => Self { width, height, pixels },
        }
    }
}

/// The size of a picture that is `width` wide and `shape` times as high, smaller when that would be too large.
pub fn fitting(width: u32, shape: f32) -> (u32, u32) {
    let shape = f64::from(shape).clamp(1e-4, 1e4);
    let most = f64::from(LARGEST_SIDE);
    let width = f64::from(width).clamp(1., most.min(most / shape).min((MOST_POINTS / shape).sqrt()).max(1.));
    (width as u32, ((width * shape).round() as u32).clamp(1, LARGEST_SIDE))
}

/// For pictures that take any shape.
pub fn limited(width: u32, height: u32) -> (u32, u32) {
    let height = height.clamp(1, LARGEST_SIDE);
    (width.clamp(1, LARGEST_SIDE.min((MOST_POINTS as u32 / height).max(1))), height)
}

#[cfg(test)]
#[path = "../tests/unit/picture.rs"]
mod tests;
