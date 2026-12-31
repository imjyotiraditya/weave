//! Drawing with the GPU.
//!
//! Where the window system tells how old the back buffer is, the area that
//! changed since then is drawn straight into it. Elsewhere the window content
//! is kept in an offscreen layer, which is updated and then copied to the back
//! buffer.

use std::ffi::CString;
use std::num::NonZeroU32;
use std::rc::Rc;

use glow::HasContext;
use glutin::config::{Config, ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext,
};
use glutin::display::{Display, GetGlDisplay, GlDisplay};
use glutin::error::ErrorKind as GlErrorKind;
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use raw_window_handle::HasWindowHandle;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

use super::egl;
use super::painter::Painter;
use crate::color::Premultiplied;
use crate::error::Error;
use crate::geometry::Rect;
use crate::graphics::backend::{Backend, Presented, renderer_error, window_error};
use crate::graphics::batch::Batches;
use crate::graphics::mesh::{TextureId, Upload};
use crate::graphics::region::{History, Region};
use crate::text;

struct Layer {
    framebuffer: glow::Framebuffer,
    color: glow::Renderbuffer,
}

enum Target {
    /// The back buffer, updated from what it held before.
    Window(History),
    /// A copy of the window content; absent until the first frame at a size,
    /// and while most of the window changes.
    Layer(Option<Layer>),
}

/// Dropped from top to bottom: each field needs the ones below it.
struct OpenGl {
    target: Target,
    painter: Painter,
    /// Belongs to the surface.
    egl: Option<egl::BufferAge>,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    config: Config,
    size: [u32; 2],
    vsync: bool,
    /// The last frame changed most of the window.
    changed_most: bool,
}

pub fn open(
    event_loop: &ActiveEventLoop,
    attributes: WindowAttributes,
    vsync: bool,
) -> Result<(Rc<Window>, Box<dyn Backend>), Error> {
    // Edges are smooth without multisampling, the window is opaque and
    // nothing has a depth: anything beyond colour only costs memory.
    let template = ConfigTemplateBuilder::new()
        .with_alpha_size(0)
        .with_depth_size(0)
        .with_stencil_size(0);
    let extras = |c: &Config| {
        let buffers = c.depth_size() + c.stencil_size();
        (c.num_samples(), c.alpha_size(), buffers)
    };
    let (window, config) = DisplayBuilder::new()
        .with_window_attributes(Some(attributes))
        .build(event_loop, template, |configs| {
            let best = configs.min_by_key(extras);
            // The builder takes no error from here.
            best.expect("the display has no OpenGL configuration with 8 bits per colour")
        })
        .map_err(window_error)?;
    let window = window.ok_or_else(|| window_error("none was created"))?;
    let backend = OpenGl::new(&window, config, vsync)?;
    Ok((Rc::new(window), Box::new(backend)))
}

impl OpenGl {
    fn new(window: &Window, config: Config, vsync: bool) -> Result<Self, Error> {
        let handle = window.window_handle().map_err(window_error)?.as_raw();
        let display = config.display();
        let gl = ContextAttributesBuilder::new().build(Some(handle));
        let gles = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::Gles(None))
            .build(Some(handle));
        // SAFETY: the handle is valid for as long as the window, which
        // `Screen` drops after the context and the surface.
        let context = unsafe {
            display
                .create_context(&config, &gl)
                .or_else(|_| display.create_context(&config, &gles))
        }
        .map_err(renderer_error)?;
        let attributes = window
            .build_surface_attributes(Default::default())
            .map_err(window_error)?;
        // SAFETY: as above.
        let surface = unsafe { display.create_window_surface(&config, &attributes) }
            .map_err(renderer_error)?;
        let context = context.make_current(&surface).map_err(renderer_error)?;
        let interval = if vsync {
            SwapInterval::Wait(NonZeroU32::MIN)
        } else {
            SwapInterval::DontWait
        };
        if let Err(e) = surface.set_swap_interval(&context, interval) {
            log::warn!("cannot choose whether to wait for the display: {e}");
        }

        // SAFETY: the context is current on this thread, and the display
        // returns the addresses of its functions.
        let gl = unsafe {
            glow::Context::from_loader_function_cstr(|name| {
                display.get_proc_address(&CString::from(name)).cast()
            })
        };
        let egl = egl::BufferAge::new(&display, &surface);
        let knows_age = egl.is_some() || glx_knows_age(&display);
        // A layer cannot be copied to the window before version 3. Without an
        // age either, every frame is drawn in full.
        let target = if knows_age || gl.version().major < 3 {
            Target::Window(History::default())
        } else {
            Target::Layer(None)
        };
        Ok(Self {
            target,
            painter: Painter::new(gl).map_err(renderer_error)?,
            egl,
            surface,
            context,
            config,
            size: [1; 2],
            vsync,
            changed_most: false,
        })
    }

    fn bind(&self, framebuffer: Option<glow::Framebuffer>) {
        let gl = self.painter.gl();
        // SAFETY: the framebuffer belongs to this context, which is current.
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, framebuffer) };
    }

    fn copy_to_window(&self, layer: glow::Framebuffer) {
        let gl = self.painter.gl();
        let [w, h] = self.size.map(|side| side as i32);
        let (mask, filter) = (glow::COLOR_BUFFER_BIT, glow::NEAREST);
        // SAFETY: plain calls on the current context, with a framebuffer it owns.
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(layer));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
            // The scissor would limit the copy as well.
            gl.disable(glow::SCISSOR_TEST);
            gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, mask, filter);
            gl.enable(glow::SCISSOR_TEST);
        }
        self.bind(None);
    }

    fn swap(&self, changed: &Region) -> Result<(), glutin::error::Error> {
        #[allow(irrefutable_let_patterns, reason = "EGL may be the only one built in")]
        if let (Surface::Egl(surface), PossiblyCurrentContext::Egl(context)) =
            (&self.surface, &self.context)
        {
            let rects = changed.rects().iter().map(|r| {
                let [x, y, width, height] = from_bottom(r, self.size[1]);
                glutin::surface::Rect::new(x, y, width, height)
            });
            return surface.swap_buffers_with_damage(context, &Vec::from_iter(rects));
        }
        self.surface.swap_buffers(&self.context)
    }
}

impl Backend for OpenGl {
    fn max_texture_side(&self) -> u32 {
        self.painter.max_texture_side()
    }

    fn draws_shapes(&self) -> bool {
        false
    }

    fn waits_for_display(&self) -> bool {
        true
    }

    fn resize(&mut self, [width, height]: [NonZeroU32; 2], scale: f32) -> Result<(), Error> {
        self.surface.resize(&self.context, width, height);
        self.size = [width.get(), height.get()];
        self.painter.resize(self.size, scale);
        match &mut self.target {
            Target::Window(history) => history.clear(),
            Target::Layer(layer) => {
                if let Some(old) = layer.take() {
                    delete(self.painter.gl(), old);
                }
            }
        }
        Ok(())
    }

    fn set_texture(&mut self, id: TextureId, upload: &Upload) -> Result<(), Error> {
        self.painter.set_texture(id, upload).map_err(renderer_error)
    }

    fn free_texture(&mut self, id: TextureId) {
        self.painter.free_texture(id);
    }

    fn begin(&mut self, damage: &Region) -> Result<Region, Error> {
        let window = Region::of_window(self.size);
        let most = damage.is_most_of(self.size);
        let again = std::mem::replace(&mut self.changed_most, most) && most;
        match &mut self.target {
            Target::Window(history) => {
                let age = match &self.egl {
                    Some(egl) => egl.get(),
                    None => self.surface.buffer_age(),
                };
                let stale = history.stale(*damage, age);
                if let (Some(egl), Some(stale)) = (&self.egl, &stale) {
                    egl.keep_outside(stale, self.size[1]);
                }
                Ok(stale.unwrap_or(window))
            }
            // Drawing the rest as well costs less than copying the layer.
            Target::Layer(layer) if again => {
                if let Some(old) = layer.take() {
                    delete(self.painter.gl(), old);
                }
                self.bind(None);
                Ok(window)
            }
            Target::Layer(Some(layer)) => {
                let framebuffer = layer.framebuffer;
                self.bind(Some(framebuffer));
                Ok(*damage)
            }
            Target::Layer(empty) => {
                // Left bound.
                let layer = create_layer(self.painter.gl(), self.size).map_err(renderer_error)?;
                *empty = Some(layer);
                Ok(window)
            }
        }
    }

    fn draw(&mut self, batches: &Batches, background: Premultiplied) -> Result<(), Error> {
        self.painter.draw(batches, background);
        if let Target::Layer(Some(layer)) = &self.target {
            self.copy_to_window(layer.framebuffer);
        }
        Ok(())
    }

    fn read_pixels(&mut self) -> Result<Vec<u8>, Error> {
        Ok(self.painter.read_pixels())
    }

    fn present(&mut self, changed: &Region) -> Result<Presented, Error> {
        match self.swap(changed) {
            Ok(()) => Ok(Presented::Shown),
            Err(e) if e.error_kind() == GlErrorKind::ContextLost => Ok(Presented::ContextLost),
            Err(e) => Err(renderer_error(e)),
        }
    }

    fn restore(self: Box<Self>, window: &Rc<Window>) -> Result<Box<dyn Backend>, Error> {
        let (config, vsync) = (self.config.clone(), self.vsync);
        // A window can only have one surface at a time.
        drop(self);
        text::reset_atlas();
        Ok(Box::new(Self::new(window, config, vsync)?))
    }
}

impl Drop for OpenGl {
    fn drop(&mut self) {
        if let Target::Layer(layer) = &mut self.target
            && let Some(layer) = layer.take()
        {
            delete(self.painter.gl(), layer);
        }
    }
}

fn create_layer(gl: &glow::Context, [width, height]: [u32; 2]) -> Result<Layer, String> {
    // SAFETY: plain calls on the current context.
    unsafe {
        let layer = Layer {
            framebuffer: gl.create_framebuffer()?,
            color: gl.create_renderbuffer()?,
        };
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(layer.color));
        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, width as i32, height as i32);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(layer.framebuffer));
        gl.framebuffer_renderbuffer(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::RENDERBUFFER,
            Some(layer.color),
        );
        match gl.check_framebuffer_status(glow::FRAMEBUFFER) {
            glow::FRAMEBUFFER_COMPLETE => Ok(layer),
            status => Err(format!("incomplete framebuffer ({status:#x})")),
        }
    }
}

fn delete(gl: &glow::Context, layer: Layer) {
    // SAFETY: both objects belong to this context and are not used again.
    unsafe {
        gl.delete_framebuffer(layer.framebuffer);
        gl.delete_renderbuffer(layer.color);
    }
}

#[cfg(all(feature = "x11", target_os = "linux"))]
fn glx_knows_age(display: &Display) -> bool {
    use glutin::display::GetDisplayExtensions;
    matches!(display, Display::Glx(glx) if glx.extensions().contains("GLX_EXT_buffer_age"))
}

#[cfg(not(all(feature = "x11", target_os = "linux")))]
fn glx_knows_age(_: &Display) -> bool {
    false
}

/// `rect` as x, y, width and height, with y counted from the bottom of a
/// surface of this height.
pub fn from_bottom(rect: &Rect, height: u32) -> [i32; 4] {
    [
        rect.x() as i32,
        height as i32 - rect.bottom() as i32,
        rect.width() as i32,
        rect.height() as i32,
    ]
}
