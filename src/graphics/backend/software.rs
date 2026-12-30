//! Drawing with the processor, into memory shared with the window system.

use std::num::NonZeroU32;
use std::rc::Rc;

use softbuffer::{Context, Rect, Surface};
use winit::event_loop::{ActiveEventLoop, OwnedDisplayHandle};
use winit::window::{Window, WindowAttributes};

use super::{Backend, Presented, renderer_error, window_error};
use crate::color::Premultiplied;
use crate::error::Error;
use crate::graphics::batch::Batches;
use crate::graphics::mesh::{TextureId, Upload};
use crate::graphics::raster::{Raster, Target, UsedHistory, to_rgba};
use crate::graphics::region::{History, Region};

struct Software {
    raster: Raster,
    surface: Surface<OwnedDisplayHandle, Rc<Window>>,
    history: History,
    used: UsedHistory,
    size: [u32; 2],
    scale: f32,
}

pub fn open(
    event_loop: &ActiveEventLoop,
    attributes: WindowAttributes,
) -> Result<(Rc<Window>, Box<dyn Backend>), Error> {
    let window = Rc::new(event_loop.create_window(attributes).map_err(window_error)?);
    let context = Context::new(event_loop.owned_display_handle()).map_err(renderer_error)?;
    let surface = Surface::new(&context, Rc::clone(&window)).map_err(renderer_error)?;
    let backend = Software {
        raster: Raster::default(),
        surface,
        history: History::default(),
        used: UsedHistory::default(),
        size: [1; 2],
        scale: 1.0,
    };
    Ok((window, Box::new(backend)))
}

impl Backend for Software {
    fn max_texture_side(&self) -> u32 {
        8192
    }

    fn draws_shapes(&self) -> bool {
        true
    }

    fn waits_for_display(&self) -> bool {
        // A browser asks for each frame when it is ready for one.
        cfg!(target_family = "wasm")
    }

    fn resize(&mut self, [width, height]: [NonZeroU32; 2], scale: f32) -> Result<(), Error> {
        self.size = [width.get(), height.get()];
        self.scale = scale;
        self.history.clear();
        self.surface.resize(width, height).map_err(renderer_error)
    }

    fn set_texture(&mut self, id: TextureId, upload: &Upload) -> Result<(), Error> {
        self.raster.set_texture(id, upload);
        Ok(())
    }

    fn free_texture(&mut self, id: TextureId) {
        self.raster.free_texture(id);
    }

    fn begin(&mut self, damage: &Region) -> Result<Region, Error> {
        let buffer = self.surface.buffer_mut().map_err(renderer_error)?;
        let stale = self.history.stale(*damage, buffer.age().into());
        Ok(stale.unwrap_or_else(|| Region::of_window(self.size)))
    }

    fn draw(&mut self, batches: &Batches, background: Premultiplied) -> Result<(), Error> {
        let mut buffer = self.surface.buffer_mut().map_err(renderer_error)?;
        let mut used = self.used.take(buffer.age().into());
        let mut target = Target::new(&mut buffer, &mut used, self.size, self.scale);
        self.raster.draw(batches, background, &mut target);
        self.used.add(used);
        Ok(())
    }

    fn read_pixels(&mut self) -> Result<Vec<u8>, Error> {
        let buffer = self.surface.buffer_mut().map_err(renderer_error)?;
        Ok(to_rgba(&buffer))
    }

    fn present(&mut self, changed: &Region) -> Result<Presented, Error> {
        let rects = changed.rects().iter().filter_map(|r| {
            Some(Rect {
                x: r.x() as u32,
                y: r.y() as u32,
                width: NonZeroU32::new(r.width() as u32)?,
                height: NonZeroU32::new(r.height() as u32)?,
            })
        });
        let rects = Vec::from_iter(rects);
        let buffer = self.surface.buffer_mut().map_err(renderer_error)?;
        buffer.present_with_damage(&rects).map_err(renderer_error)?;
        Ok(Presented::Shown)
    }

    fn restore(self: Box<Self>, _: &Rc<Window>) -> Result<Box<dyn Backend>, Error> {
        Ok(self)
    }
}
