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
    pub fn new(corners: &[Vertex; 3], spots: &[Spot; 3]) -> Self {
        let colors = corners.each_ref().map(|v| v.color);
        let [a, b, c] = colors;
        if a == b && b == c {
            return Self::One(pack(a));
        }
        let none = Premultiplied::TRANSPARENT;
        let color = colors.into_iter().find(|&c| c != none).unwrap_or(none);
        if colors.iter().all(|&c| c == color || c == none) {
            let share = colors.map(|c| if c == none { 0.0 } else { 256.0 });
            return Self::Fading(pack(color), Slope::new(spots, share));
        }
        let channels = colors.map(|c| pack(c).to_le_bytes());
        Self::Many(std::array::from_fn(|i| {
            Slope::new(spots, channels.map(|c| c[i].into()))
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

/// A value that changes evenly across a triangle.
#[derive(Clone, Copy)]
pub struct Slope {
    start: i64,
    pub along_x: i64,
    along_y: i64,
    from: [i64; 2],
}

impl Slope {
    /// The value with these `values` at the corners.
    pub fn new(&[a, b, c]: &[Spot; 3], [va, vb, vc]: [f32; 3]) -> Self {
        // Steeper than this only happens within less than a pixel.
        const STEEP: f64 = (1_i64 << 40) as f64;
        let fixed = |v: f64| nearest((v * (1 << SHARE) as f64).clamp(-STEEP, STEEP));
        let pixel = (1 << POINT) as f64;
        let part = pixel / area([a, b, c]) as f64;
        let (to_b, to_c) = (f64::from(vb - va), f64::from(vc - va));
        let along_x = (to_b * (c[1] - a[1]) as f64 - to_c * (b[1] - a[1]) as f64) * part;
        let along_y = (to_c * (b[0] - a[0]) as f64 - to_b * (c[0] - a[0]) as f64) * part;
        let from = a.map(|v| v >> POINT);
        // From the corner to the centre of the pixel it is in.
        let [dx, dy] = [0, 1].map(|i| from[i] as f64 + 0.5 - a[i] as f64 / pixel);
        Self {
            start: fixed(f64::from(va) + along_x * dx + along_y * dy),
            along_x: fixed(along_x),
            along_y: fixed(along_y),
            from,
        }
    }

    pub fn at(&self, x: i64, y: i64) -> i64 {
        self.start + self.along_x * (x - self.from[0]) + self.along_y * (y - self.from[1])
    }
}
