//! What draws a frame and puts it on the window.

use std::num::NonZeroU32;
use std::rc::Rc;

use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes};

use super::batch::Batches;
use super::mesh::{TextureId, Upload};
use super::region::Region;
use crate::app::App;
use crate::color::Premultiplied;
use crate::error::{Error, ErrorKind};

#[cfg(all(feature = "gpu", windows))]
mod direct3d;
#[cfg(all(feature = "gpu", not(windows)))]
mod opengl;
#[cfg(feature = "software")]
mod software;

#[cfg(all(feature = "gpu", windows))]
use direct3d as gpu;
#[cfg(all(feature = "gpu", not(windows)))]
use opengl as gpu;

#[cfg(not(any(feature = "gpu", feature = "software")))]
compile_error!("ruthless needs one of the features `gpu` and `software` to draw");

/// What draws the window; see [`App::renderer`](crate::App::renderer).
///
/// The default is the GPU where it is built in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Renderer {
    /// The GPU, through Direct3D 11 on Windows, WebGL 2 in a browser and OpenGL
    /// or OpenGL ES elsewhere.
    #[cfg(feature = "gpu")]
    #[default]
    Gpu,
    /// The processor. Loads no graphics driver, which saves most of the memory
    /// a window takes. Large areas that change in every frame cost more.
    #[cfg(feature = "software")]
    #[cfg_attr(not(feature = "gpu"), default)]
    Software,
}

/// How a frame ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Presented {
    Shown,
    /// The GPU was reset or switched off, and everything on it is gone.
    #[cfg_attr(
        not(feature = "gpu"),
        expect(dead_code, reason = "only a GPU can be lost")
    )]
    ContextLost,
}

/// Regions are in physical pixels.
pub(crate) trait Backend {
    fn max_texture_side(&self) -> u32;

    /// Whether it draws boxes and text by itself instead of getting them as
    /// triangles.
    fn draws_shapes(&self) -> bool;

    /// Whether `present` can wait until the display is ready for a frame.
    fn waits_for_display(&self) -> bool;

    fn resize(&mut self, size: [NonZeroU32; 2], scale: f32) -> Result<(), Error>;

    /// Creates a texture, or replaces part of one.
    fn set_texture(&mut self, id: TextureId, upload: &Upload) -> Result<(), Error>;

    fn free_texture(&mut self, id: TextureId);

    /// Starts a frame that differs from the last one in `damage`. Returns what
    /// has to be drawn: also what changed while the buffer was not in use.
    fn begin(&mut self, damage: &Region) -> Result<Region, Error>;

    /// How many frames ago the buffer was last drawn, if painting over what it
    /// shows can cost less than clearing it. Call it after `begin`.
    fn paints_over(&self) -> Option<u32> {
        None
    }

    fn draw(&mut self, batches: &Batches, background: Premultiplied) -> Result<(), Error>;

    /// The drawn frame as RGBA rows, top row first. Call it before `present`.
    fn read_pixels(&mut self) -> Result<Vec<u8>, Error>;

    fn present(&mut self, changed: &Region) -> Result<Presented, Error>;

    /// Starts again in the same window after the context was lost.
    fn restore(self: Box<Self>, window: &Rc<Window>) -> Result<Box<dyn Backend>, Error>;
}

/// Opens a window together with what draws it.
pub(crate) fn open(
    app: &App,
    event_loop: &ActiveEventLoop,
    attributes: WindowAttributes,
) -> Result<(Rc<Window>, Box<dyn Backend>), Error> {
    match app.renderer {
        #[cfg(feature = "gpu")]
        Renderer::Gpu => gpu::open(event_loop, attributes, app.vsync),
        #[cfg(feature = "software")]
        Renderer::Software => software::open(event_loop, attributes),
    }
}

fn renderer_error(e: impl Into<Box<dyn std::error::Error>>) -> Error {
    Error::new(ErrorKind::Renderer, e)
}

fn window_error(e: impl Into<Box<dyn std::error::Error>>) -> Error {
    Error::new(ErrorKind::Window, e)
}
