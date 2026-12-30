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
    let pair = |shift: u32| add_pair(under >> shift, (color >> shift) & PAIR, through);
    (pair(0) | pair(8) << 8) & RGB
}

/// `color` in front of a row, as strong as `mask` says for each pixel.
pub fn mask_row(row: &mut [u32], mask: &[u8], color: u32) {
    let (blocks, rest) = row.as_chunks_mut::<8>();
    let (masks, mask_rest) = mask.as_chunks::<8>();
    for (block, mask) in blocks.iter_mut().zip(masks) {
        match u64::from_ne_bytes(*mask) {
            0 => {}
            u64::MAX => fill_row(block, color),
            _ => mask_block(block, mask, color),
        }
    }
    for (under, &share) in rest.iter_mut().zip(mask_rest) {
        *under = over(*under, multiply(color, u32::from(share) * 0x0101_0101));
    }
}

/// [`over`] and [`multiply`] without their shortcuts, so that the compiler
/// computes several pixels at once.
fn mask_block(block: &mut [u32; 8], mask: &[u8; 8], color: u32) {
    let (even, odd, alpha) = (color & PAIR, (color >> 8) & 255, color >> 24);
    for (under, &share) in block.iter_mut().zip(mask) {
        let share = u32::from(share);
        let through = 255 - divide(alpha * share);
        *under = add_pair(*under, divide(even * share), through)
            | add_pair(*under >> 8, divide(odd * share), through) << 8;
    }
}

/// The `texels` of an image in front of a row, multiplied by `color`.
pub fn image_row(row: &mut [u32], texels: &[u32], color: u32) {
    let (blocks, rest) = row.as_chunks_mut::<8>();
    let (images, image_rest) = texels.as_chunks::<8>();
    for (block, texels) in blocks.iter_mut().zip(images) {
        // Most of an image is either opaque or empty.
        if texels.iter().fold(0, |any, t| any | t) == 0 {
            continue;
        }
        if color != u32::MAX {
            over_eight(block, scale(bytes(*texels), bytes([color; 8])));
        } else if texels.iter().fold(u32::MAX, |all, t| all & t) >> 24 == 255 {
            *block = texels.map(|texel| texel & RGB);
        } else {
            over_eight(block, bytes(*texels));
        }
    }
    for (under, &texel) in rest.iter_mut().zip(image_rest) {
        *under = over(*under, multiply(color, texel));
    }
}

/// The channels of eight pixels, which the compiler computes together.
type Eight = [u8; 32];

fn bytes(pixels: [u32; 8]) -> Eight {
    let mut bytes = [0; 32];
    for (bytes, pixel) in bytes.as_chunks_mut().0.iter_mut().zip(pixels) {
        *bytes = pixel.to_le_bytes();
    }
    bytes
}

/// White, this opaque.
fn gray(share: u8) -> u32 {
    let pair = u32::from(share) | u32::from(share) << 8;
    pair | pair << 16
}

/// `a * b / 255`, rounded.
#[inline(always)]
fn scale(a: Eight, b: Eight) -> Eight {
    std::array::from_fn(|i| {
        let product = u16::from(a[i]) * u16::from(b[i]) + 128;
        ((product + (product >> 8)) >> 8) as u8
    })
}

/// [`over`] for eight pixels.
#[inline(always)]
fn over_eight(under: &mut [u32; 8], colors: Eight) {
    let mut through = [0; 8];
    for (through, color) in through.iter_mut().zip(colors.as_chunks::<4>().0) {
        *through = gray(255 - color[3]);
    }
    add_eight(under, bytes(through), colors);
}

/// Lets as much of eight pixels `through` and adds `colors`.
#[inline(always)]
fn add_eight(under: &mut [u32; 8], through: Eight, colors: Eight) {
    let below = scale(bytes(*under), through);
    // A colour may be brighter than its alpha, to add light.
    let sum: Eight = std::array::from_fn(|i| below[i].saturating_add(colors[i]));
    for (under, sum) in under.iter_mut().zip(sum.as_chunks().0) {
        *under = u32::from_le_bytes(*sum) & RGB;
    }
}

/// Two channels of `color` in front of those of `under`.
#[inline(always)]
fn add_pair(under: u32, color: u32, through: u32) -> u32 {
    let sum = divide((under & PAIR) * through) + color;
    // A colour may be brighter than its alpha, to add light.
    let full = ((sum >> 8) & 0x0001_0001) * 255;
    (sum | full) & PAIR
}

pub fn fill_row(row: &mut [u32], color: u32) {
    if color >> 24 == 255 {
        row.fill(color & RGB);
    } else if color != 0 {
        let (blocks, rest) = row.as_chunks_mut::<8>();
        let (through, colors) = (
            bytes([gray(255 - (color >> 24) as u8); 8]),
            bytes([color; 8]),
        );
        for block in blocks {
            add_eight(block, through, colors);
        }
        for under in rest {
            *under = over(*under, color);
        }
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

    #[test]
    fn an_image_gets_the_colours_of_its_pixels() {
        let mixed = (0..256_u32).map(|i| i.wrapping_mul(0x9e37_79b9).rotate_left(i % 32));
        // Opaque and empty for a while, then anything.
        let texels = [0xff12_3456; 20].into_iter().chain([0; 20]).chain(mixed);
        let texels = Vec::from_iter(texels);
        for color in [
            0,
            0x0101_0101,
            0x8080_8080,
            u32::MAX,
            0xff12_80fe,
            0x8040_0170,
        ] {
            for under in [0, RGB, 0x0012_80fe] {
                let expected = texels
                    .iter()
                    .map(|&texel| over(under, multiply(color, texel)));
                let mut row = vec![under; texels.len()];
                image_row(&mut row, &texels, color);
                assert_eq!(row, Vec::from_iter(expected), "{color:#x} on {under:#x}");
            }
        }
    }

    #[test]
    fn a_row_gets_the_colours_of_its_pixels() {
        let mask = Vec::from_iter(0..=255);
        // Opaque, faded, transparent, and brighter than its alpha.
        for color in [0xffe6_edf3, u32::MAX, 0x8040_8010, 0, 0x20ff_c080] {
            for under in [0, RGB, 0x0012_80fe] {
                // Rows that start and end anywhere, some of one strength only.
                for part in [&mask[..], &mask[3..250], &mask[7..9], &[255; 19], &[0; 19]] {
                    let expected = part.iter().map(|&share| {
                        let texel = u32::from(share) * 0x0101_0101;
                        over(under, multiply(color, texel))
                    });
                    let mut row = vec![under; part.len()];
                    mask_row(&mut row, part, color);
                    assert_eq!(row, Vec::from_iter(expected), "{color:#x} on {under:#x}");
                }
            }
        }
    }
}
