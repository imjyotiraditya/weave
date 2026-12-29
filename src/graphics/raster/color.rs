//! Colours as `0xAARRGGBB`, multiplied by their alpha.

use crate::color::Premultiplied;

pub const RGB: u32 = 0x00ff_ffff;
/// Every other channel, to compute two at once.
const PAIR: u32 = 0x00ff_00ff;

/// Rows of `0x00RRGGBB` as RGBA.
pub fn to_rgba(pixels: &[u32]) -> Vec<u8> {
    let rgba = |p: &u32| (p << 8 | 0xff).to_be_bytes();
    pixels.iter().flat_map(rgba).collect()
}

pub fn pack(Premultiplied([r, g, b, a]): Premultiplied) -> u32 {
    u32::from_be_bytes([a, r, g, b])
}

/// Two channels divided by 255, rounded.
fn divide(pair: u32) -> u32 {
    let pair = pair + 0x0080_0080;
    ((pair + ((pair >> 8) & PAIR)) >> 8) & PAIR
}

/// From `a` to `b`; `share` goes up to 256.
pub fn blend(a: u32, b: u32, share: u32) -> u32 {
    let mix = |a: u32, b: u32| (a & PAIR) * (256 - share) + (b & PAIR) * share + 0x0080_0080;
    (mix(a, b) >> 8) & PAIR | mix(a >> 8, b >> 8) & !PAIR
}

pub fn multiply(color: u32, texel: u32) -> u32 {
    match (color, texel) {
        (0, _) | (_, 0) => 0,
        (_, u32::MAX) => color,
        (u32::MAX, _) => texel,
        // Glyphs are white, more or less opaque.
        _ if texel == (texel >> 24) * 0x0101_0101 => {
            let share = texel >> 24;
            divide((color & PAIR) * share) | divide(((color >> 8) & PAIR) * share) << 8
        }
        _ => {
            let (color, texel) = (color.to_be_bytes(), texel.to_be_bytes());
            u32::from_be_bytes(std::array::from_fn(|i| {
                divide(u32::from(color[i]) * u32::from(texel[i])) as u8
            }))
        }
    }
}

/// `color` in front of `under`.
pub fn over(under: u32, color: u32) -> u32 {
    if color == 0 {
        return under;
    }
    let through = 255 - (color >> 24);
    if through == 0 {
        return color & RGB;
    }
    let pair = |under: u32, color: u32| {
        let sum = divide((under & PAIR) * through) + (color & PAIR);
        // A colour may be brighter than its alpha, to add light.
        let full = ((sum >> 8) & 0x0001_0001) * 255;
        (sum | full) & PAIR
    };
    (pair(under, color) | pair(under >> 8, color >> 8) << 8) & RGB
}

pub fn fill_row(row: &mut [u32], color: u32) {
    if color >> 24 == 255 {
        row.fill(color & RGB);
    } else if color != 0 {
        row.iter_mut()
            .for_each(|under| *under = over(*under, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_blend_and_never_overflow() {
        assert_eq!(over(0x0000_00ff, 0xff00_0000), 0);
        assert_eq!(over(0x00ff_ffff, 0x0080_8080), RGB, "light is added");
        for alpha in 0..=255 {
            let white = pack(Premultiplied([alpha; 4]));
            assert_eq!(over(RGB, white), RGB);
            assert_eq!(over(0, white) & 255, u32::from(alpha));
        }
        assert_eq!(blend(0, u32::MAX, 128), 0x8080_8080);
        assert_eq!(multiply(0x80ff_4000, 0x80ff_ffff), 0x40ff_4000);
    }
}
