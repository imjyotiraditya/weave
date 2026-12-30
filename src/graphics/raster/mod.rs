//! Drawing without a GPU. A pixel gets the same colour whatever area is redrawn.

mod boxes;
mod color;
mod texture;
mod triangles;
mod used;

use std::collections::HashMap;
use std::ops::Range;

use self::boxes::{CornerCache, draw_box};
use self::color::{RGB, mask_row, pack};
use self::texture::{Texels, Texture};
use self::triangles::Triangles;
use super::batch::{Batches, Command, Draw, pixels};
use super::mesh::{ATLAS, TextureId, Upload};
use crate::color::Premultiplied;
use crate::geometry::Rect;
use crate::text::GlyphBox;

pub(crate) use self::color::to_rgba;
pub(crate) use self::used::{Used, UsedHistory};

/// Rows drawn at a time: few enough for their pixels to stay in the cache while
/// one shape is drawn over another.
const BAND: usize = 32;

/// The pixels to draw to, as rows of `0x00RRGGBB`.
pub(crate) struct Target<'a> {
    pixels: &'a mut [u32],
    used: &'a mut Used,
    size: [u32; 2],
    scale: f32,
    /// The rows drawn at the moment.
    band: Range<i64>,
}

impl<'a> Target<'a> {
    /// `used` is about the same pixels.
    pub fn new(pixels: &'a mut [u32], used: &'a mut Used, size: [u32; 2], scale: f32) -> Self {
        Self {
            pixels,
            used,
            size,
            scale,
            band: 0..size[1].into(),
        }
    }

    /// The pixels to draw inside `area`: left, top, right and bottom.
    fn clip(&self, area: Rect) -> [i64; 4] {
        let [left, top, right, bottom] = pixels(area, self.scale, self.size).map(i64::from);
        let top = top.max(self.band.start);
        [left, top, right, bottom.min(self.band.end).max(top)]
    }

    /// Pixels to draw to.
    fn row(&mut self, y: i64, x: &Range<i64>) -> &mut [u32] {
        self.used.mark(y, x);
        let start = y as usize * self.size[0] as usize;
        &mut self.pixels[start + x.start as usize..start + x.end as usize]
    }

    /// Leaves only the background.
    fn clear(&mut self, y: i64, x: &Range<i64>) {
        let width = self.size[0] as usize;
        let start = y as usize * width;
        self.used
            .clear(y, x, &mut self.pixels[start..start + width]);
    }
}

/// The rows a command may draw in.
fn rows_of(command: &Command, glyphs: &[GlyphBox], target: &Target<'_>) -> Range<i64> {
    let (clip, rows) = match command {
        Command::Clear { area, .. } => (*area, None),
        Command::Draw(draw) => (draw.clip, None),
        Command::Box(clip, shape) => {
            let rect = shape.rect.scale(target.scale).round_out();
            (*clip, Some(rect.y() as i64..rect.bottom() as i64))
        }
        Command::Text {
            clip, glyphs: run, ..
        } => {
            let glyphs = &glyphs[run.clone()];
            let top = glyphs.iter().map(|g| g.at[1]).min();
            let bottom = glyphs.iter().map(|g| g.at[1] + i32::from(g.size[1])).max();
            let rows = i64::from(top.unwrap_or(0))..i64::from(bottom.unwrap_or(0));
            (*clip, Some(rows))
        }
    };
    let [_, top, _, bottom] = target.clip(clip);
    let rows = rows.unwrap_or(top..bottom);
    rows.start.max(top)..rows.end.min(bottom)
}

#[derive(Default)]
pub(crate) struct Raster {
    textures: HashMap<TextureId, Texture>,
    triangles: Triangles,
    corners: CornerCache,
    /// The rows each command of a group draws in.
    rows: Vec<Range<i64>>,
}

impl Raster {
    /// Creates a texture, or replaces part of one.
    pub fn set_texture(&mut self, id: TextureId, upload: &Upload) {
        match (upload.at, self.textures.get_mut(&id)) {
            (Some(at), Some(texture)) => texture.replace(at, upload),
            _ => {
                let texture = Texture::new(upload, id == ATLAS);
                self.textures.insert(id, texture);
            }
        }
    }

    pub fn free_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }

    pub fn draw(&mut self, batches: &Batches, background: Premultiplied, target: &mut Target<'_>) {
        target.used.prepare(target.size, pack(background) & RGB);
        let is_draw = |command: &Command| matches!(command, Command::Draw(_));
        let mut commands = &batches.commands[..];
        while let Some((first, rest)) = commands.split_first() {
            if let Command::Draw(draw) = first {
                self.draw_triangles(batches, draw, target);
                commands = rest;
                continue;
            }
            let count = commands.iter().position(is_draw);
            let (group, rest) = commands.split_at(count.unwrap_or(commands.len()));
            self.draw_in_bands(batches, group, target);
            commands = rest;
        }
    }

    fn draw_triangles(&mut self, batches: &Batches, draw: &Draw, target: &mut Target<'_>) {
        if let Some(texture) = self.textures.get(&draw.texture) {
            self.triangles.draw(batches, draw, texture, target);
        }
    }

    fn draw_in_bands(&mut self, batches: &Batches, group: &[Command], target: &mut Target<'_>) {
        let mut rows = std::mem::take(&mut self.rows);
        rows.clear();
        rows.extend(group.iter().map(|c| rows_of(c, &batches.glyphs, target)));
        let whole = target.band.clone();
        for top in whole.clone().step_by(BAND) {
            target.band = top..(top + BAND as i64).min(whole.end);
            for (command, rows) in group.iter().zip(&rows) {
                if rows.start < target.band.end && target.band.start < rows.end {
                    self.draw_shape(batches, command, target);
                }
            }
        }
        target.band = whole;
        self.rows = rows;
    }

    fn draw_shape(&mut self, batches: &Batches, command: &Command, target: &mut Target<'_>) {
        match command {
            Command::Clear { covered: true, .. } => {}
            Command::Clear { area, .. } => {
                let [left, top, right, bottom] = target.clip(*area);
                for y in top..bottom {
                    target.clear(y, &(left..right));
                }
            }
            Command::Box(clip, shape) => draw_box(shape, *clip, &mut self.corners, target),
            Command::Text {
                clip,
                color,
                glyphs,
            } => {
                let clip = target.clip(*clip);
                for glyph in &batches.glyphs[glyphs.clone()] {
                    self.draw_glyph(glyph, pack(*color), clip, target);
                }
            }
            // Has a group of its own.
            Command::Draw(_) => {}
        }
    }

    fn draw_glyph(
        &self,
        glyph: &GlyphBox,
        color: u32,
        [left, top, right, bottom]: [i64; 4],
        target: &mut Target<'_>,
    ) {
        let Some(Texture {
            size: [stride, _],
            texels: Texels::Mask(mask),
            ..
        }) = self.textures.get(&ATLAS)
        else {
            return;
        };
        let [x, y] = glyph.at.map(i64::from);
        let [width, height] = glyph.size.map(i64::from);
        let columns = x.max(left)..(x + width).min(right);
        if columns.is_empty() {
            return;
        }
        let [u, v] = glyph.uv.map(usize::from);
        for row in y.max(top)..(y + height).min(bottom) {
            let start = (v + (row - y) as usize) * stride + u + (columns.start - x) as usize;
            let pixels = target.row(row, &columns);
            mask_row(pixels, &mask[start..start + pixels.len()], color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::boxes::draw_any_box;
    use super::triangles::{is_convex, spot};
    use super::*;
    use crate::color::Color;
    use crate::geometry::{Corners, Point};
    use crate::graphics::batch::RoundBox;
    use crate::graphics::mesh::{Fill, Mesh, Pixels, Vertex};
    use crate::graphics::shape::{Ring, add_box, add_masked_box, add_polygon, filled};
    use crate::text::{reset_atlas, round_corner, take_upload};

    const SIZE: u32 = 32;
    const WINDOW: Rect = Rect::new(0.0, 0.0, SIZE as f32, SIZE as f32);
    const VEIL: Color = Color::rgba(255, 255, 255, 100);

    fn draw_batches(raster: &mut Raster, batches: &Batches) -> Vec<u32> {
        let mut pixels = vec![0; (SIZE * SIZE) as usize];
        let mut used = Used::default();
        let mut target = Target::new(&mut pixels, &mut used, [SIZE; 2], 1.0);
        raster.draw(batches, Color::BLACK.into(), &mut target);
        pixels
    }

    fn draw(mesh: &Mesh, size: [u32; 2], pixels: Pixels) -> Vec<u32> {
        let mut raster = Raster::default();
        let at = None;
        raster.set_texture(mesh.texture, &Upload { at, size, pixels });
        let mut batches = Batches::default();
        batches.clear(WINDOW);
        batches.push(WINDOW, mesh, Point::ZERO, 1.0);
        draw_batches(&mut raster, &batches)
    }

    fn draw_plain(mesh: &Mesh) -> Vec<u32> {
        draw(mesh, [2, 2], Pixels::Mask(vec![255; 4]))
    }

    #[test]
    fn a_fan_covers_each_pixel_once() {
        // Any pixel drawn twice or not at all would have another colour.
        let mut mesh = Mesh::default();
        let corner = |i: u32| {
            let (sin, cos) = (i as f32 * 0.7).sin_cos();
            Point::new(16.0 + 60.0 * cos, 16.0 + 60.0 * sin)
        };
        mesh.vertex(Point::new(13.37, 17.21), VEIL);
        for i in 0..9 {
            mesh.vertex(corner(i), VEIL);
        }
        (1..9).for_each(|i| mesh.triangle([0, i, i + 1]));
        // The last corner passes the first, so close the circle by hand.
        mesh.vertices[9].pos = corner(0);
        let pixels = draw_plain(&mesh);
        assert!(pixels.iter().all(|&p| p == 0x0064_6464), "{pixels:x?}");
    }

    #[test]
    fn a_fan_looks_like_its_triangles() {
        let ring = |radius: [f32; 12]| {
            let mut mesh = Mesh::default();
            for (i, radius) in radius.into_iter().enumerate() {
                let (sin, cos) = (i as f32 * std::f32::consts::TAU / 12.0).sin_cos();
                mesh.vertex(Point::new(15.3 + radius * cos, 16.8 + radius * sin), VEIL);
            }
            mesh
        };
        let convex = ring([13.0; 12]);
        let star = ring(std::array::from_fn(|i| if i % 2 == 0 { 13.0 } else { 4.0 }));
        for (mesh, convex) in [(convex, true), (star, false)] {
            let (mut fan, mut apart) = (mesh.clone(), mesh);
            fan.fan(0, 12);
            // In this order no triangle continues the one before.
            for i in [1, 3, 5, 7, 9, 2, 4, 6, 8, 10] {
                apart.triangle([0, i, i + 1]);
            }
            let outline = Vec::from_iter(fan.vertices.iter().map(|v| spot(v.pos, 1.0)));
            assert_eq!(is_convex(&outline), convex);
            assert_eq!(draw_plain(&fan), draw_plain(&apart));
        }
    }

    #[test]
    fn a_smooth_edge_looks_like_its_triangles_in_any_clip() {
        let corners = [(4.2, 3.1), (27.8, 6.4), (24.3, 28.9), (7.7, 22.2)];
        let mut mesh = Mesh::default();
        let corner = |i: usize| Vertex {
            pos: Point::new(corners[i].0, corners[i].1),
            uv: [1; 2],
            color: Color::rgba(250, 160 + 20 * i as u8, 90, 230).into(),
        };
        add_polygon(&mut mesh, corners.len(), corner, 1.0);
        let pixels = draw_plain(&mesh);

        // In this order no two triangles that share a side follow each other.
        let (triangles, _) = mesh.indices.as_chunks::<3>();
        let every_other = |from: usize| triangles.iter().skip(from).step_by(2);
        let mut apart = mesh.clone();
        apart.indices = every_other(0)
            .chain(every_other(1))
            .flatten()
            .copied()
            .collect();
        for (a, b) in pixels.iter().zip(draw_plain(&apart)) {
            let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
            let near = a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 3);
            assert!(near, "{a:?} is not {b:?}");
        }

        let mut batches = Batches::default();
        batches.clear(WINDOW);
        for i in 0..SIZE * SIZE / 4 {
            let at = |i: u32| (2 * i) as f32;
            let part = Rect::new(at(i % (SIZE / 2)), at(i / (SIZE / 2)), 2.0, 2.0);
            batches.push(part, &mesh, Point::ZERO, 1.0);
        }
        let mut raster = Raster::default();
        let (at, size) = (None, [2, 2]);
        let white = Pixels::Mask(vec![255; 4]);
        raster.set_texture(
            mesh.texture,
            &Upload {
                at,
                size,
                pixels: white,
            },
        );
        assert_eq!(draw_batches(&mut raster, &batches), pixels);
    }

    #[test]
    fn a_box_looks_like_its_triangles() {
        for (x, y, width, height, radius) in [
            (4.0, 5.0, 20.0, 18.0, 0.0),
            (4.0, 5.0, 20.0, 18.0, 6.0),
            (4.3, 5.6, 20.0, 18.0, 6.0),
            (4.0, 5.0, 12.0, 12.0, 6.0),
            (4.0, 5.0, 13.0, 13.0, 6.5),
            (4.5, 5.0, 12.0, 12.0, 6.0),
            (-5.0, 20.0, 60.0, 30.0, 9.0),
            (3.0, 8.0, 25.0, 1.0, 0.0),
            (3.0, 8.25, 25.0, 1.0, 0.0),
        ] {
            let rect = Rect::new(x, y, width, height);
            let color = Color::rgba(255, 128, 64, 200);
            let mut mesh = Mesh::default();
            let fill = Fill::solid(color);
            add_box(&mut mesh, rect, radius.into(), &filled(1.0), 1.0, fill);
            let expected = draw_plain(&mesh);

            let mut batches = Batches::default();
            batches.clear(WINDOW);
            let shape = RoundBox {
                rect,
                corners: radius.into(),
                color: color.into(),
            };
            batches.push_box(WINDOW, &shape, Point::ZERO, 1.0);
            let pixels = draw_batches(&mut Raster::default(), &batches);
            let red = |p: &u32| (p >> 16) as u8;
            for (a, b) in pixels.iter().zip(&expected) {
                // The triangles cut the round corners a little short.
                assert!(red(a).abs_diff(red(b)) <= 50, "{rect:?}, {radius}");
            }

            let Some(corner) = round_corner(radius) else {
                continue;
            };
            let mut mesh = Mesh::default();
            add_masked_box(&mut mesh, rect, corner, 1.0, color.into());
            let atlas = take_upload().expect("a corner was added");
            let expected = draw(&mesh, atlas.size, atlas.pixels);
            let whole = x.fract() == 0.0 && y.fract() == 0.0;
            for (a, b) in pixels.iter().zip(&expected) {
                let most = if whole { 2 } else { 50 };
                assert!(red(a).abs_diff(red(b)) <= most, "{rect:?}, {radius}");
            }
            reset_atlas();
        }
    }

    #[test]
    fn remembered_corners_change_nothing() {
        let color = Color::rgba(255, 128, 64, 200);
        let mut raster = Raster::default();
        for i in 0..4000_i32 {
            // Any size and place, by quarters and thirds of a pixel.
            let part = |step: i32, of: i32| (i * step % of) as f32;
            let rect = Rect::new(
                part(7, 60) / 4.0 - 4.0,
                part(11, 45) / 3.0 - 3.0,
                part(13, 90) / 4.0 + 0.25,
                part(17, 70) / 3.0 + 0.25,
            );
            let most = rect.width().min(rect.height()) / 2.0;
            let radius = |step: i32| most * part(step, 5) / 4.0;
            let shape = RoundBox {
                rect,
                corners: Corners {
                    top_start: radius(1),
                    top_end: radius(2),
                    bottom_end: radius(3),
                    bottom_start: radius(5),
                },
                color: color.into(),
            };
            let mut batches = Batches::default();
            batches.clear(WINDOW);
            batches.push_box(WINDOW, &shape, Point::ZERO, 1.0);
            let pixels = draw_batches(&mut raster, &batches);
            let mut expected = vec![0; (SIZE * SIZE) as usize];
            let mut used = Used::default();
            used.prepare([SIZE; 2], 0);
            let mut target = Target::new(&mut expected, &mut used, [SIZE; 2], 1.0);
            draw_any_box(&shape, &rect, target.clip(WINDOW), &mut target);
            for (at, (a, b)) in pixels.iter().zip(&expected).enumerate() {
                let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
                let near = a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 2);
                let (x, y) = (at as u32 % SIZE, at as u32 / SIZE);
                assert!(near, "{a:?} is not {b:?} at {x}, {y} of {shape:?}");
            }
        }
    }

    #[test]
    fn a_box_far_larger_than_the_window_is_drawn() {
        for (far, radius) in [(1e6, 0.0), (1e6, 1e6), (1e12, 0.0), (1e30, 20.0)] {
            let shape = RoundBox {
                rect: Rect::new(-far, -far, 2.0 * far, 2.0 * far),
                corners: radius.into(),
                color: Color::WHITE.into(),
            };
            let mut batches = Batches::default();
            batches.clear(WINDOW);
            batches.push_box(WINDOW, &shape, Point::ZERO, 1.0);
            let pixels = draw_batches(&mut Raster::default(), &batches);
            assert!(pixels.iter().all(|&p| p == 0x00ff_ffff), "{far}, {radius}");
        }
    }

    #[test]
    fn thin_triangles_across_the_corner_of_the_window_are_drawn() {
        let mut state = 1_u32;
        let mut place = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            SIZE as f32 - 8.0 + (state >> 8) as f32 % 160.0 / 10.0
        };
        for _ in 0..2000 {
            let mut mesh = Mesh::default();
            let at = Point::new(place(), place());
            mesh.vertex(at, VEIL);
            mesh.vertex(at + Point::new(0.3, 0.0), VEIL);
            mesh.vertex(Point::new(place(), place()), VEIL);
            mesh.triangle([0, 1, 2]);
            draw_plain(&mesh);
        }
    }

    #[test]
    fn a_texture_at_its_own_size_is_copied() {
        let image = (0..48).step_by(3).map(|i| Color::rgb(i, i + 1, i + 2));
        let mut mesh = Mesh::default();
        mesh.reset(TextureId(1));
        let rect = Rect::new(5.0, 6.0, 4.0, 4.0);
        let fill = Fill::stretched(rect, Color::WHITE);
        let whole = Ring {
            inset: 0.0,
            opacity: 1.0,
        };
        add_box(&mut mesh, rect, 0.0.into(), &[whole], 1.0, fill);
        let image = Pixels::Color(image.map(Into::into).collect());
        let pixels = draw(&mesh, [4, 4], image);
        for (i, value) in (0..48).step_by(3).enumerate() {
            let at = (6 + i / 4) * SIZE as usize + 5 + i % 4;
            assert_eq!(pixels[at].to_be_bytes(), [0, value, value + 1, value + 2]);
        }
    }

    #[test]
    fn a_glyph_is_cut_off_at_the_clip() {
        let mut raster = Raster::default();
        let upload = Upload {
            at: None,
            size: [4, 4],
            pixels: Pixels::Mask(vec![255; 16]),
        };
        raster.set_texture(ATLAS, &upload);
        let mut batches = Batches::new(true);
        batches.clear(WINDOW);
        let clip = Rect::new(0.0, 0.0, 10.0, 10.0);
        let glyph = GlyphBox {
            at: [8, -2],
            uv: [0, 0],
            size: [4, 4],
        };
        batches.push_text(clip, [glyph].iter(), Color::WHITE.into(), Point::ZERO, 1.0);
        let pixels = draw_batches(&mut raster, &batches);
        assert_eq!(pixels.iter().filter(|&&p| p != 0).count(), 4);
    }
}
