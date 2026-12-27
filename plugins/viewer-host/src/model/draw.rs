//! Draws triangles: the nearest one wins at each point, and those that face the viewer are lighter.

use std::thread;

use plugin_api::viewer::View;

use super::{Point, Shape};
use crate::Picture;

/// Each point is made of this many beside and above each other, so that edges are smooth.
const FINER: usize = 2;
/// How far away the viewer stands. The model has a radius of 1.
const AWAY: f32 = 3.4;
/// Nothing nearer than this is drawn, because it would be behind the viewer.
const NEAREST: f32 = 0.05;
const ZOOM: (f32, f32) = (0.2, 60.);
const PAINT: [f32; 3] = [205., 190., 180.];
const FEW: usize = 20_000;

/// A model in the middle of the space, with a radius of 1.
pub struct Ready {
    points: Vec<Point>,
    triangles: Vec<[u32; 3]>,
}

/// How the space becomes a picture.
struct Lens {
    scale: f32,
    middle: (f32, f32),
}

/// A corner on the picture, and how near it is. Near things have larger numbers.
type Corner = [f32; 3];

impl Ready {
    /// The model has at least one triangle, and all its corners are numbers.
    pub fn new(shape: Shape) -> Self {
        let Shape { mut points, triangles, y_is_up } = shape;
        // Only corners that are used count for the size.
        let used = || triangles.iter().flatten().map(|at| points[*at as usize]);
        let least = used().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]).unwrap_or_default();
        let most = used().reduce(|a, b| [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]).unwrap_or_default();
        // Halves first, because two large numbers together can be more than there is.
        let middle: Point = std::array::from_fn(|side| least[side] / 2. + most[side] / 2.);
        let half: Point = std::array::from_fn(|side| most[side] / 2. - least[side] / 2.);
        let radius = f64::hypot(f64::from(half[0]).hypot(half[1].into()), half[2].into()).max(1e-30);
        for point in &mut points {
            let [x, y, z] = std::array::from_fn(|side| ((point[side] - middle[side]) as f64 / radius) as f32);
            *point = if y_is_up { [x, -z, y] } else { [x, y, z] };
        }
        Self { points, triangles }
    }

    pub fn count(&self) -> usize {
        self.triangles.len()
    }

    /// See-through where there is no model.
    pub fn draw(&self, view: View, width: u32, height: u32) -> Picture {
        let (wide, high) = (width as usize * FINER, height as usize * FINER);
        let threads = if self.count() < FEW { 2 } else { thread::available_parallelism().map_or(4, usize::from) };
        // At a zoom of 1 the ball around the model just fits.
        let zoom = finite(view.zoom).clamp(ZOOM.0, ZOOM.1) * 0.97;
        let scale = wide.min(high) as f32 / 2. * (AWAY * AWAY - 1.).sqrt() * zoom;
        let lens = Lens { scale, middle: (wide as f32 / 2., high as f32 / 2.) };
        let corners = self.corners(view, &lens, threads);
        let rows = high.div_ceil(threads).next_multiple_of(FINER);
        let mut fine = vec![(0_f32, 0_f32); wide * high];
        thread::scope(|scope| {
            for (at, band) in fine.chunks_mut(rows * wide).enumerate() {
                let (corners, lens) = (&corners, &lens);
                scope.spawn(move || {
                    for triangle in &self.triangles {
                        fill(band, at * rows, wide, triangle.map(|corner| corners[corner as usize]), lens);
                    }
                });
            }
        });
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        for rows in fine.chunks(wide * FINER) {
            for x in 0..width as usize {
                let (mut light, mut count) = (0., 0_u32);
                for (row, column) in (0..FINER * FINER).map(|at| (at / FINER, at % FINER)) {
                    let point = rows[row * wide + x * FINER + column];
                    if point.0 > 0. {
                        light += point.1;
                        count += 1;
                    }
                }
                let light = light / count.max(1) as f32;
                pixels.extend(PAINT.map(|paint| (paint * light).min(255.) as u8));
                pixels.push((count * 255 / (FINER * FINER) as u32) as u8);
            }
        }
        Picture { width, height, pixels }
    }

    /// Where each corner is on the picture.
    fn corners(&self, view: View, lens: &Lens, threads: usize) -> Vec<Corner> {
        let (turn_sin, turn_cos) = finite(view.around).sin_cos();
        let (tilt_sin, tilt_cos) = finite(view.above).sin_cos();
        let place = |point: &Point| {
            let [x, y, z] = *point;
            let (x, y) = (x * turn_cos - y * turn_sin, x * turn_sin + y * turn_cos);
            let (y, z) = (y * tilt_cos - z * tilt_sin, y * tilt_sin + z * tilt_cos);
            let far = y + AWAY;
            let near = if far > NEAREST { 1. / far } else { -1. };
            [lens.middle.0 + x * lens.scale * near, lens.middle.1 - z * lens.scale * near, near]
        };
        let mut corners = vec![[0.; 3]; self.points.len()];
        let part = self.points.len().div_ceil(threads).max(1);
        thread::scope(|scope| {
            for (corners, points) in corners.chunks_mut(part).zip(self.points.chunks(part)) {
                scope.spawn(move || corners.iter_mut().zip(points).for_each(|(corner, point)| *corner = place(point)));
            }
        });
        corners
    }
}

fn finite(number: f32) -> f32 {
    if number.is_finite() { number } else { 0. }
}

/// Draws one triangle into the rows of `band`, which begins at the row `first`. Each point of it is how near it is
/// and how light.
fn fill(band: &mut [(f32, f32)], first: usize, wide: usize, [a, b, c]: [Corner; 3], lens: &Lens) {
    let least = |side: usize| a[side].min(b[side]).min(c[side]);
    let most = |side: usize| a[side].max(b[side]).max(c[side]);
    let rows = band.len() / wide;
    let (top, bottom) = (least(1).max(first as f32), most(1).min((first + rows) as f32));
    let (left, right) = (least(0).max(0.), most(0).min(wide as f32));
    if top >= bottom || left >= right || least(2) <= 0. {
        return;
    }
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if area.abs() < 1e-9 {
        return;
    }
    // How near it is changes evenly over the picture.
    let slope_x = ((b[2] - a[2]) * (c[1] - a[1]) - (c[2] - a[2]) * (b[1] - a[1])) / area;
    let slope_y = ((c[2] - a[2]) * (b[0] - a[0]) - (b[2] - a[2]) * (c[0] - a[0])) / area;
    let light = lens.light(slope_x, slope_y, a);
    for y in top as usize..(bottom.ceil() as usize).min(first + rows) {
        let middle = y as f32 + 0.5;
        // The part of this row between the edges.
        let (mut from, mut to) = (left, right);
        for (one, two) in [(a, b), (b, c), (c, a)] {
            let (x, y) = (two[0] - one[0], two[1] - one[1]);
            // Above zero inside.
            let at_zero = ((middle - one[1]) * x + one[0] * y) * area.signum();
            let step = -y * area.signum();
            if step > 0. {
                from = from.max(-at_zero / step);
            } else if step < 0. {
                to = to.min(at_zero / -step);
            } else if at_zero < 0. {
                to = from;
            }
        }
        let (from, to) = ((from - 0.5).ceil().max(0.) as usize, ((to - 0.5).ceil().max(0.) as usize).min(wide));
        let row = (y - first) * wide;
        for x in from..to {
            let near = a[2] + (x as f32 + 0.5 - a[0]) * slope_x + (middle - a[1]) * slope_y;
            let point = &mut band[row + x];
            if near > point.0 {
                *point = (near, light);
            }
        }
    }
}

impl Lens {
    /// How light a flat area is. Light comes from the viewer and a little from the upper left. Both sides are the
    /// same, because many files do not know which one is outside.
    fn light(&self, slope_x: f32, slope_y: f32, corner: Corner) -> f32 {
        // Where the area would be in the middle of the picture. With the slopes, that gives its direction.
        let middle = corner[2] + (self.middle.0 - corner[0]) * slope_x + (self.middle.1 - corner[1]) * slope_y;
        let away = [slope_x * self.scale, middle, -slope_y * self.scale];
        let length = away.iter().map(|side| side * side).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
        let lit = (away[0] * 0.35 + away[1] * 0.8 - away[2] * 0.49) / length;
        0.35 + 0.8 * lit.max(0.)
    }
}
