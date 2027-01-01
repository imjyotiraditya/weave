//! sRGB colour with straight (non-premultiplied) alpha.

/// An 8-bit sRGB colour with straight alpha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Opacity, from 0 to 255.
    pub a: u8,
}

impl Color {
    /// No colour at all.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    /// Opaque black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// Opaque white.
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    /// An opaque colour.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// A colour with this opacity.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// From `0xRRGGBB`.
    pub const fn hex(rgb: u32) -> Self {
        Self::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    }

    /// The same colour with alpha scaled by `opacity` (0.0 to 1.0).
    pub fn with_opacity(self, opacity: f32) -> Self {
        Self {
            a: (self.a as f32 * opacity.clamp(0.0, 1.0)).round() as u8,
            ..self
        }
    }

    /// The colour between two in sRGB space; `t` is clamped to 0.0..=1.0.
    /// Each counts by its alpha, so a colour that fades out stays the same.
    pub fn lerp(self, to: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let from_share = f32::from(self.a) * (1.0 - t);
        let to_share = f32::from(to.a) * t;
        let alpha = from_share + to_share;
        if alpha == 0.0 {
            return Self::TRANSPARENT;
        }
        let mix = |a: u8, b: u8| {
            let sum = f32::from(a) * from_share + f32::from(b) * to_share;
            (sum / alpha).round() as u8
        };
        Self::rgba(
            mix(self.r, to.r),
            mix(self.g, to.g),
            mix(self.b, to.b),
            alpha.round() as u8,
        )
    }

    /// Whether it draws nothing.
    pub fn is_transparent(self) -> bool {
        self.a == 0
    }
}

/// A colour that changes along a value, through stops in ascending order.
///
/// ```
/// # use ruthless::{Color, Gradient};
/// const HEAT: Gradient<2> = Gradient([(20.0, Color::hex(0x3870ff)), (90.0, Color::hex(0xfb2c2c))]);
/// assert_eq!(HEAT.at(10.0), Color::hex(0x3870ff));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient<const N: usize>(pub [(f32, Color); N]);

impl<const N: usize> Gradient<N> {
    /// The colour at `value`; beyond the ends, that of the nearest stop.
    pub fn at(&self, value: f32) -> Color {
        let after = self.0.partition_point(|stop| stop.0 <= value);
        let before = after.checked_sub(1).map(|i| self.0[i]);
        match (before, self.0.get(after)) {
            (Some((from, a)), Some(&(to, b))) => a.lerp(b, (value - from) / (to - from)),
            (Some((_, only)), None) | (None, Some(&(_, only))) => only,
            (None, None) => Color::TRANSPARENT,
        }
    }
}

/// Red, green, blue and alpha, the first three multiplied by the last, as they
/// are blended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(transparent)]
pub(crate) struct Premultiplied(pub [u8; 4]);

impl Premultiplied {
    pub const TRANSPARENT: Self = Self([0; 4]);

    pub fn is_opaque(self) -> bool {
        self.0[3] == u8::MAX
    }

    /// The same colour at `opacity`, from 0.0 to 1.0.
    pub fn faded(self, opacity: f32) -> Self {
        if opacity >= 1.0 {
            return self;
        }
        Self(self.0.map(|v| (f32::from(v) * opacity + 0.5) as u8))
    }
}

impl From<Color> for Premultiplied {
    fn from(Color { r, g, b, a }: Color) -> Self {
        let part = |v: u8| ((u32::from(v) * u32::from(a) + 127) / 255) as u8;
        Self([part(r), part(g), part(b), a])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_lerp() {
        assert_eq!(Color::hex(0x3870FF), Color::rgb(0x38, 0x70, 0xFF));
        assert_eq!(
            Color::BLACK.lerp(Color::WHITE, 0.5),
            Color::rgb(128, 128, 128)
        );
        assert_eq!(Color::WHITE.with_opacity(0.5).a, 128);
        assert_eq!(
            Color::WHITE.lerp(Color::TRANSPARENT, 0.5),
            Color::rgba(255, 255, 255, 128)
        );
    }

    #[test]
    fn premultiplied_keeps_the_ends() {
        let color = Color::rgba(200, 100, 0, 128);
        assert_eq!(Premultiplied::from(color).0, [100, 50, 0, 128]);
        let white = Premultiplied::from(Color::WHITE);
        assert_eq!(white.0, [255; 4]);
        assert_eq!(white.faded(0.0), Premultiplied::TRANSPARENT);
    }
}
