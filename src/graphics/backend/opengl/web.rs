//! Drawing with the GPU in a browser.
//!
//! The canvas keeps what was drawn, so only what changed is drawn again.

use std::cell::Cell;
use std::num::NonZeroU32;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{Event, HtmlCanvasElement, WebGl2RenderingContext, WebGlContextAttributes};
use winit::event_loop::ActiveEventLoop;
use winit::platform::web::WindowExtWebSys;
use winit::window::{Window, WindowAttributes};

use super::painter::Painter;
use crate::color::Premultiplied;
use crate::error::Error;
use crate::graphics::backend::{Backend, Presented, renderer_error, window_error};
use crate::graphics::batch::Batches;
use crate::graphics::mesh::{TextureId, Upload};
use crate::graphics::region::Region;
use crate::text;

const LOST: &str = "webglcontextlost";
const RESTORED: &str = "webglcontextrestored";

type Listener = Closure<dyn FnMut(Event)>;

struct WebGl {
    painter: Painter,
    canvas: HtmlCanvasElement,
    /// Nothing is drawn yet at this size.
    fresh: bool,
    size: [u32; 2],
    /// The context was lost and is back, without anything that was on it.
    restored: Rc<Cell<bool>>,
    listeners: [(&'static str, Listener); 2],
}

pub fn open(
    event_loop: &ActiveEventLoop,
    attributes: WindowAttributes,
    _vsync: bool,
) -> Result<(Rc<Window>, Box<dyn Backend>), Error> {
    let window = Rc::new(event_loop.create_window(attributes).map_err(window_error)?);
    let backend = WebGl::new(&window)?;
    Ok((window, Box::new(backend)))
}

impl WebGl {
    fn new(window: &Rc<Window>) -> Result<Self, Error> {
        let canvas = window
            .canvas()
            .ok_or_else(|| window_error("it has no canvas"))?;
        let attributes = WebGlContextAttributes::new();
        attributes.set_alpha(false);
        attributes.set_antialias(false);
        attributes.set_depth(false);
        attributes.set_preserve_drawing_buffer(true);
        let context = canvas
            .get_context_with_context_options("webgl2", &attributes)
            .ok()
            .flatten()
            .ok_or_else(|| renderer_error("the browser has no WebGL 2"))?
            .unchecked_into::<WebGl2RenderingContext>();
        let gl = glow::Context::from_webgl2_context(context);
        let restored = Rc::new(Cell::new(false));
        let is_back = Rc::clone(&restored);
        let window = Rc::clone(window);
        let listeners = [
            // A context whose loss is not handled never comes back.
            (LOST, Closure::new(|event: Event| event.prevent_default())),
            (
                RESTORED,
                Closure::new(move |_| {
                    is_back.set(true);
                    window.request_redraw();
                }),
            ),
        ];
        for (name, listener) in &listeners {
            canvas
                .add_event_listener_with_callback(name, listener.as_ref().unchecked_ref())
                .map_err(|_| window_error("its canvas takes no listeners"))?;
        }
        Ok(Self {
            painter: Painter::new(gl).map_err(renderer_error)?,
            canvas,
            fresh: true,
            size: [1; 2],
            restored,
            listeners,
        })
    }
}

impl Backend for WebGl {
    fn max_texture_side(&self) -> u32 {
        self.painter.max_texture_side()
    }

    fn draws_shapes(&self) -> bool {
        false
    }

    fn waits_for_display(&self) -> bool {
        // The browser asks for each frame when it is ready for one.
        true
    }

    fn resize(&mut self, size: [NonZeroU32; 2], scale: f32) -> Result<(), Error> {
        self.size = size.map(NonZeroU32::get);
        self.canvas.set_width(self.size[0]);
        self.canvas.set_height(self.size[1]);
        self.painter.resize(self.size, scale);
        self.fresh = true;
        Ok(())
    }

    fn set_texture(&mut self, id: TextureId, upload: &Upload) -> Result<(), Error> {
        self.painter.set_texture(id, upload).map_err(renderer_error)
    }

    fn free_texture(&mut self, id: TextureId) {
        self.painter.free_texture(id);
    }

    fn begin(&mut self, damage: &Region) -> Result<Region, Error> {
        Ok(if std::mem::take(&mut self.fresh) {
            Region::of_window(self.size)
        } else {
            *damage
        })
    }

    fn draw(&mut self, batches: &Batches, background: Premultiplied) -> Result<(), Error> {
        self.painter.draw(batches, background);
        Ok(())
    }

    fn read_pixels(&mut self) -> Result<Vec<u8>, Error> {
        Ok(self.painter.read_pixels())
    }

    fn present(&mut self, _: &Region) -> Result<Presented, Error> {
        Ok(if self.restored.get() {
            Presented::ContextLost
        } else {
            Presented::Shown
        })
    }

    fn restore(self: Box<Self>, window: &Rc<Window>) -> Result<Box<dyn Backend>, Error> {
        drop(self);
        text::reset_atlas();
        Ok(Box::new(Self::new(window)?))
    }
}

impl Drop for WebGl {
    fn drop(&mut self) {
        for (name, listener) in &self.listeners {
            // It can only fail for a listener that is not a function.
            let _ = self
                .canvas
                .remove_event_listener_with_callback(name, listener.as_ref().unchecked_ref());
        }
    }
}
