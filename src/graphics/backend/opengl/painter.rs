//! Drawing with OpenGL 2.1 or later, OpenGL ES 2 or later, or WebGL 2.
//!
//! Nothing else uses the context, so state that never changes is set once.

use std::collections::HashMap;
use std::mem::{offset_of, size_of};

use glow::HasContext;

use crate::color::Premultiplied;
use crate::geometry::Rect;
use crate::graphics::batch::{Batches, Command, pixels};
use crate::graphics::mesh::{Pixels, TextureId, Upload, Vertex};

const VERTEX_SHADER: &str = "
uniform vec2 u_scale;
uniform vec2 u_uv_scale;
IN vec2 a_pos;
IN vec2 a_uv;
IN vec4 a_color;
OUT vec2 v_uv;
OUT vec4 v_color;
void main() {
    gl_Position = vec4(a_pos * u_scale + vec2(-1.0, 1.0), 0.0, 1.0);
    v_uv = a_uv * u_uv_scale;
    v_color = a_color;
}";

// Colours are blended as sRGB values, which is what text is drawn for. A little
// noise, less than one step of 8-bit colour, hides bands in gradients, which are
// left of their texture. It is most of the work for a small GPU, and so is high
// precision, so only what needs them has them.
const FRAGMENT_SHADER: &str = "
uniform sampler2D u_texture;
IN HIGH vec2 v_uv;
IN vec4 v_color;
void main() {
    vec4 color = v_color * TEXTURE(u_texture, v_uv);
    if (v_uv.x < 0.0) {
        HIGH float noise = fract(0.06711056 * gl_FragCoord.x + 0.00583715 * gl_FragCoord.y);
        noise = (fract(52.9829189 * noise) - 0.5) * 0.95;
        color.rgb += noise / 255.0;
    }
    FRAGMENT = color;
}";

/// Only OpenGL ES tells precisions apart, and version 2 leaves it to the GPU
/// whether fragments can have a high one.
const PRECISION: &str = "
#ifdef GL_ES
precision mediump float;
#if __VERSION__ >= 300 || defined(GL_FRAGMENT_PRECISION_HIGH)
#define HIGH highp
#else
#define HIGH mediump
#endif
#else
#define HIGH
#endif
";

/// Name, number of values, type and offset of each vertex attribute.
const ATTRIBUTES: [(&str, i32, u32, usize); 3] = [
    ("a_pos", 2, glow::FLOAT, offset_of!(Vertex, pos)),
    ("a_uv", 2, glow::SHORT, offset_of!(Vertex, uv)),
    ("a_color", 4, glow::UNSIGNED_BYTE, offset_of!(Vertex, color)),
];

/// The first lines of both shaders, which hide the differences between the
/// versions of the shading language.
fn shader_header(gl: &glow::Context, vertex: bool) -> String {
    let version = gl.version();
    let (line, modern) = match (version.is_embedded, version.major, version.minor) {
        (true, 3.., _) => ("#version 300 es", true),
        (true, ..) => ("#version 100", false),
        (false, 4.., _) | (false, 3, 1..) => ("#version 140", true),
        (false, ..) => ("#version 120", false),
    };
    let names = match (modern, vertex) {
        (true, true) => "#define IN in\n#define OUT out",
        (true, false) => {
            "#define IN in\n#define TEXTURE texture\n#define FRAGMENT f_color\nout vec4 f_color;"
        }
        (false, true) => "#define IN attribute\n#define OUT varying",
        (false, false) => {
            "#define IN varying\n#define TEXTURE texture2D\n#define FRAGMENT gl_FragColor"
        }
    };
    // Vertices have high precision everywhere.
    let precision = if vertex { "" } else { PRECISION };
    format!("{line}\n{precision}{names}\n")
}

struct Texture {
    name: glow::Texture,
    /// From the positions in vertices to a share of the texture.
    uv_scale: [f32; 2],
}

/// How opacities are stored.
#[derive(Clone, Copy)]
enum MaskFormat {
    /// One byte, which is read as all four channels.
    Red,
    /// Two bytes, for versions that cannot do that.
    LuminanceAlpha,
}

impl MaskFormat {
    fn new(gl: &glow::Context) -> Self {
        let version = gl.version();
        let swizzles = version.is_embedded
            || (version.major, version.minor) >= (3, 3)
            || gl.supported_extensions().contains("GL_ARB_texture_swizzle");
        // WebGL leaves them out of OpenGL ES 3.
        if version.major >= 3 && swizzles && !cfg!(target_family = "wasm") {
            Self::Red
        } else {
            Self::LuminanceAlpha
        }
    }
}

pub(crate) struct Painter {
    gl: glow::Context,
    program: glow::Program,
    scale: Option<glow::UniformLocation>,
    uv_scale: Option<glow::UniformLocation>,
    mask_format: MaskFormat,
    /// Absent before OpenGL 3, which has no such objects.
    vertex_array: Option<glow::VertexArray>,
    buffers: [glow::Buffer; 2],
    textures: HashMap<TextureId, Texture>,
    size: [u32; 2],
    pixels_per_point: f32,
}

impl Painter {
    /// `gl` must be current on this thread for as long as the painter lives.
    pub fn new(gl: glow::Context) -> Result<Self, String> {
        // SAFETY: the context is current, and every object used belongs to it.
        unsafe {
            let program = link(&gl)?;
            gl.use_program(Some(program));
            let texture = gl.get_uniform_location(program, "u_texture");
            gl.uniform_1_i32(texture.as_ref(), 0);
            let vertex_array = if gl.version().major >= 3 {
                let array = gl.create_vertex_array()?;
                gl.bind_vertex_array(Some(array));
                Some(array)
            } else {
                None
            };
            let buffers = [gl.create_buffer()?, gl.create_buffer()?];
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffers[0]));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(buffers[1]));
            for location in 0..ATTRIBUTES.len() {
                gl.enable_vertex_attrib_array(location as u32);
            }
            gl.enable(glow::SCISSOR_TEST);
            gl.enable(glow::BLEND);
            // Colours are multiplied by their alpha beforehand.
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.active_texture(glow::TEXTURE0);
            Ok(Self {
                scale: gl.get_uniform_location(program, "u_scale"),
                uv_scale: gl.get_uniform_location(program, "u_uv_scale"),
                mask_format: MaskFormat::new(&gl),
                gl,
                program,
                vertex_array,
                buffers,
                textures: HashMap::new(),
                size: [0; 2],
                pixels_per_point: 1.0,
            })
        }
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn gl(&self) -> &glow::Context {
        &self.gl
    }

    /// The longest side a texture may have.
    pub fn max_texture_side(&self) -> u32 {
        // SAFETY: a query on the current context.
        let side = unsafe { self.gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) };
        side.max(0) as u32
    }

    /// Sets the size to draw at, in physical pixels.
    pub fn resize(&mut self, size: [u32; 2], pixels_per_point: f32) {
        self.size = size;
        self.pixels_per_point = pixels_per_point;
        let [width, height] = size.map(|side| side as f32 / pixels_per_point);
        // SAFETY: plain calls on the current context, whose program is in use.
        unsafe {
            self.gl.viewport(0, 0, size[0] as i32, size[1] as i32);
            self.gl
                .uniform_2_f32(self.scale.as_ref(), 2.0 / width, -2.0 / height);
        }
    }

    /// Creates a texture, or replaces part of one.
    pub fn set_texture(&mut self, id: TextureId, upload: &Upload) -> Result<(), String> {
        let gl = &self.gl;
        let [width, height] = upload.size.map(|side| side as i32);
        let doubled: Vec<u8>;
        let (stored, format, bytes): (u32, u32, &[u8]) = match (&upload.pixels, self.mask_format) {
            (Pixels::Color(color), _) => (glow::RGBA, glow::RGBA, bytemuck::cast_slice(color)),
            (Pixels::Mask(mask), MaskFormat::Red) => (glow::R8, glow::RED, mask),
            (Pixels::Mask(mask), MaskFormat::LuminanceAlpha) => {
                doubled = mask.iter().flat_map(|&v| [v, v]).collect();
                (glow::LUMINANCE_ALPHA, glow::LUMINANCE_ALPHA, &doubled)
            }
        };
        let data = glow::PixelUnpackData::Slice(Some(bytes));
        let (target, byte) = (glow::TEXTURE_2D, glow::UNSIGNED_BYTE);
        if let Some([x, y]) = upload.at
            && let Some(texture) = self.textures.get(&id)
        {
            let (x, y) = (x as i32, y as i32);
            // SAFETY: `data` holds the pixels in the format named, and rows
            // are not padded.
            unsafe {
                gl.bind_texture(target, Some(texture.name));
                gl.tex_sub_image_2d(target, 0, x, y, width, height, format, byte, data);
            }
            return Ok(());
        }
        let name = match self.textures.get(&id) {
            Some(texture) => texture.name,
            // SAFETY: a plain call on the current context.
            None => unsafe { gl.create_texture()? },
        };
        let mut parameters = vec![
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ];
        if format == glow::RED {
            let channels = [
                glow::TEXTURE_SWIZZLE_R,
                glow::TEXTURE_SWIZZLE_G,
                glow::TEXTURE_SWIZZLE_B,
                glow::TEXTURE_SWIZZLE_A,
            ];
            parameters.extend(channels.map(|channel| (channel, glow::RED)));
        }
        // SAFETY: as above.
        unsafe {
            gl.bind_texture(target, Some(name));
            for (parameter, value) in parameters {
                gl.tex_parameter_i32(target, parameter, value as i32);
            }
            let stored = stored as i32;
            gl.tex_image_2d(target, 0, stored, width, height, 0, format, byte, data);
        }
        let uv_scale = id.uv_scale(upload.size);
        self.textures.insert(id, Texture { name, uv_scale });
        Ok(())
    }

    pub fn free_texture(&mut self, id: TextureId) {
        if let Some(texture) = self.textures.remove(&id) {
            // SAFETY: the texture belongs to this context and is not used again.
            unsafe { self.gl.delete_texture(texture.name) };
        }
    }

    /// Draws into the bound framebuffer.
    pub fn draw(&self, batches: &Batches, background: Premultiplied) {
        let gl = &self.gl;
        let [r, g, b, a] = background.0.map(|v| f32::from(v) / 255.0);
        // SAFETY: the buffers are bound to this context, every index is below
        // the number of vertices uploaded, and the vertex layout is `Vertex`'s.
        unsafe {
            gl.clear_color(r, g, b, a);
            let vertices = bytemuck::cast_slice(&batches.vertices);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vertices, glow::DYNAMIC_DRAW);
            let indices = bytemuck::cast_slice(&batches.indices);
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, indices, glow::DYNAMIC_DRAW);
            let mut base = None;
            let mut texture = None;
            for command in &batches.commands {
                let draw = match command {
                    Command::Clear { area, covered } => {
                        self.clear(*area, *covered);
                        continue;
                    }
                    Command::Draw(draw) => draw,
                    // Recorded as triangles for this backend.
                    Command::Box(..) | Command::Text { .. } => continue,
                };
                let Some(source) = self.textures.get(&draw.texture) else {
                    continue;
                };
                if texture.replace(source.name) != Some(source.name) {
                    let [x, y] = source.uv_scale;
                    gl.bind_texture(glow::TEXTURE_2D, Some(source.name));
                    gl.uniform_2_f32(self.uv_scale.as_ref(), x, y);
                }
                if base.replace(draw.base) != Some(draw.base) {
                    self.read_vertices_from(draw.base);
                }
                self.scissor(draw.clip);
                gl.draw_elements(
                    glow::TRIANGLES,
                    draw.indices.len() as i32,
                    glow::UNSIGNED_SHORT,
                    (draw.indices.start * size_of::<u16>()) as i32,
                );
            }
        }
    }

    /// # Safety
    ///
    /// The painter's vertex buffer must be bound.
    unsafe fn read_vertices_from(&self, first: usize) {
        let stride = size_of::<Vertex>();
        for (location, (_, values, kind, offset)) in ATTRIBUTES.into_iter().enumerate() {
            let start = (first * stride + offset) as i32;
            // SAFETY: the caller has bound the buffer the offsets refer to.
            unsafe {
                self.gl.vertex_attrib_pointer_f32(
                    location as u32,
                    values,
                    kind,
                    kind == glow::UNSIGNED_BYTE,
                    stride as i32,
                    start,
                );
            }
        }
    }

    fn scissor(&self, area: Rect) {
        let [left, top, right, bottom] = pixels(area, self.pixels_per_point, self.size);
        let y = self.size[1] as i32 - bottom;
        // SAFETY: a plain call on the current context.
        unsafe { self.gl.scissor(left, y, right - left, bottom - top) };
    }

    /// Clearing the whole window without a scissor tells a tile-based GPU that
    /// it need not load the old content, so that is done even if it is covered.
    fn clear(&self, area: Rect, covered: bool) {
        let [width, height] = self.size.map(|side| side as i32);
        let whole = pixels(area, self.pixels_per_point, self.size) == [0, 0, width, height];
        if covered && !whole {
            return;
        }
        // SAFETY: plain calls on the current context.
        unsafe {
            if whole {
                self.gl.disable(glow::SCISSOR_TEST);
            } else {
                self.scissor(area);
            }
            self.gl.clear(glow::COLOR_BUFFER_BIT);
            if whole {
                self.gl.enable(glow::SCISSOR_TEST);
            }
        }
    }

    /// The pixels of the bound framebuffer as RGBA rows, top row first.
    pub fn read_pixels(&self) -> Vec<u8> {
        let [width, height] = self.size;
        let row = width as usize * 4;
        let mut data = vec![0; row * height as usize];
        let target = glow::PixelPackData::Slice(Some(&mut data));
        let (format, kind) = (glow::RGBA, glow::UNSIGNED_BYTE);
        // SAFETY: the slice has room for four bytes per pixel.
        unsafe {
            self.gl
                .read_pixels(0, 0, width as i32, height as i32, format, kind, target);
        }
        data.chunks_exact(row).rev().flatten().copied().collect()
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        // SAFETY: the objects belong to this context and are not used again.
        unsafe {
            self.gl.delete_program(self.program);
            for texture in self.textures.values() {
                self.gl.delete_texture(texture.name);
            }
            for buffer in self.buffers {
                self.gl.delete_buffer(buffer);
            }
            if let Some(array) = self.vertex_array {
                self.gl.delete_vertex_array(array);
            }
        }
    }
}

/// # Safety
///
/// `gl` must be current on this thread.
unsafe fn link(gl: &glow::Context) -> Result<glow::Program, String> {
    // SAFETY: the caller has made the context current.
    unsafe {
        let program = gl.create_program()?;
        let sources = [
            (glow::VERTEX_SHADER, VERTEX_SHADER),
            (glow::FRAGMENT_SHADER, FRAGMENT_SHADER),
        ];
        for (kind, source) in sources {
            let shader = gl.create_shader(kind)?;
            let header = shader_header(gl, kind == glow::VERTEX_SHADER);
            gl.shader_source(shader, &(header + source));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            // It lives on for as long as the program needs it.
            gl.delete_shader(shader);
        }
        for (location, (name, ..)) in ATTRIBUTES.into_iter().enumerate() {
            gl.bind_attrib_location(program, location as u32, name);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        Ok(program)
    }
}
