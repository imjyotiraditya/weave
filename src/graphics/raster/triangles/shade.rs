//! Values that change across a triangle.

use super::{HALF, POINT, SHARE, Spot, area, nearest};
use crate::color::Premultiplied;
use crate::graphics::mesh::Vertex;
use crate::graphics::raster::color::{blend, pack};

/// The colours between the corners of a triangle.
pub enum Shade {
    One(u32),
    /// One colour that fades out, as on every smooth edge.
    Fading(u32, Slope),
    /// Blue, green, red and alpha.
    Many([Slope; 4]),
}

impl Shade {
    pub fn new(corners: &[Vertex; 3], plane: &Plane) -> Self {
        let colors = corners.each_ref().map(|v| v.color);
        let [a, b, c] = colors;
        if a == b && b == c {
            return Self::One(pack(a));
        }
        let none = Premultiplied::TRANSPARENT;
        let color = colors.into_iter().find(|&c| c != none).unwrap_or(none);
        if colors.iter().all(|&c| c == color || c == none) {
            let share = colors.map(|c| if c == none { 0.0 } else { 256.0 });
            return Self::Fading(pack(color), plane.slope(share));
        }
        let channels = colors.map(|c| pack(c).to_le_bytes());
        Self::Many(std::array::from_fn(|i| {
            plane.slope(channels.map(|c| c[i].into()))
        }))
    }

    /// Whether all pixels of a row have the same colour.
    pub fn is_level(&self) -> bool {
        match self {
            Self::One(_) => true,
            Self::Fading(_, share) => share.along_x == 0,
            Self::Many(channels) => channels.iter().all(|c| c.along_x == 0),
        }
    }

    /// The colours of a row of pixels inside the triangle, from `x` on.
    pub fn colors(&self, x: i64, y: i64, row: &mut [u32]) {
        match self {
            Self::One(color) => row.fill(*color),
            Self::Fading(color, share) => {
                let mut share = share.from(x, y);
                for pixel in row {
                    *pixel = blend(0, *color, share.next(256));
                }
            }
            Self::Many(channels) => {
                let mut channels = channels.each_ref().map(|c| c.from(x, y));
                for pixel in row {
                    let bytes = channels.each_mut().map(|c| c.next(255) as u8);
                    *pixel = u32::from_le_bytes(bytes);
                }
            }
        }
    }

    pub fn at(&self, x: i64, y: i64) -> u32 {
        let value = |s: &Slope, max: i64| ((s.at(x, y) + HALF) >> SHARE).clamp(0, max) as u32;
        match self {
            Self::One(color) => *color,
            Self::Fading(color, share) => blend(0, *color, value(share, 256)),
            Self::Many(channels) => {
                u32::from_le_bytes(channels.each_ref().map(|c| value(c, 255) as u8))
            }
        }
    }
}

/// The place of a triangle, for the values that change across it.
pub struct Plane {
    /// The sides from the first corner to the others, divided by the area.
    to_b: [f64; 2],
    to_c: [f64; 2],
    /// The pixel the first corner is in, and from there to its centre.
    from: [i64; 2],
    to_centre: [f64; 2],
}

impl Plane {
    /// The area must not be zero.
    pub fn new(&[a, b, c]: &[Spot; 3]) -> Self {
        let pixel = (1 << POINT) as f64;
        let part = pixel / area([a, b, c]) as f64;
        let side = |to: Spot| [0, 1].map(|i| (to[i] - a[i]) as f64 * part);
        let from = a.map(|v| v >> POINT);
        Self {
            to_b: side(b),
            to_c: side(c),
            from,
            to_centre: [0, 1].map(|i| from[i] as f64 + 0.5 - a[i] as f64 / pixel),
        }
    }

    /// The value with these `values` at the corners.
    pub fn slope(&self, [a, b, c]: [f32; 3]) -> Slope {
        // Steeper than this only happens within less than a pixel.
        const STEEP: f64 = (1_i64 << 40) as f64;
        let fixed = |v: f64| nearest((v * (1 << SHARE) as f64).clamp(-STEEP, STEEP));
        let (to_b, to_c) = (f64::from(b - a), f64::from(c - a));
        let along_x = to_b * self.to_c[1] - to_c * self.to_b[1];
        let along_y = to_c * self.to_b[0] - to_b * self.to_c[0];
        let [dx, dy] = self.to_centre;
        Slope {
            start: fixed(f64::from(a) + along_x * dx + along_y * dy),
            along_x: fixed(along_x),
            along_y: fixed(along_y),
            from: self.from,
        }
    }
}

/// A value that changes evenly across a triangle.
#[derive(Clone, Copy)]
pub struct Slope {
    start: i64,
    pub along_x: i64,
    along_y: i64,
    from: [i64; 2],
}

impl Slope {
    /// The values from a pixel inside the triangle to the end of its row.
    fn from(&self, x: i64, y: i64) -> Steps {
        // In there they fit, whatever is cut off on the way.
        Steps {
            value: (self.at(x, y) + HALF) as i32,
            step: self.along_x as i32,
        }
    }

    pub fn at(&self, x: i64, y: i64) -> i64 {
        self.start + self.along_x * (x - self.from[0]) + self.along_y * (y - self.from[1])
    }
}

struct Steps {
    value: i32,
    step: i32,
}

impl Steps {
    /// The value at the next pixel, from 0 to `max`.
    fn next(&mut self, max: i32) -> u32 {
        let value = (self.value >> SHARE).clamp(0, max);
        self.value = self.value.wrapping_add(self.step);
        value as u32
    }
}
