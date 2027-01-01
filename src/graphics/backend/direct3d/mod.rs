//! Drawing with the GPU on Windows.
//!
//! The window has two buffers that take turns and keep their content, so only
//! what changed since a buffer was last shown is drawn again. The system is told
//! what changed as well.

mod painter;

use std::num::NonZeroU32;
use std::rc::Rc;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_MWA_NO_ALT_ENTER,
    DXGI_MWA_NO_WINDOW_CHANGES, DXGI_PRESENT, DXGI_PRESENT_PARAMETERS, DXGI_SCALING_NONE,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice1, IDXGIFactory2, IDXGISwapChain1,
};
use windows::core::{Interface, Result as WindowsResult};
use winit::event_loop::ActiveEventLoop;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{Window, WindowAttributes};

use self::painter::Painter;
use crate::color::Premultiplied;
use crate::error::Error;
use crate::graphics::backend::{Backend, Presented, renderer_error, window_error};
use crate::graphics::batch::Batches;
use crate::graphics::mesh::{TextureId, Upload};
use crate::graphics::region::{History, Region};
use crate::text;

const BUFFERS: u32 = 2;

/// Dropped from top to bottom: the painter lets go of the buffers at the end.
struct Direct3d {
    /// The buffer to draw into; absent while the GPU is lost.
    target: Option<ID3D11RenderTargetView>,
    chain: IDXGISwapChain1,
    painter: Painter,
    history: History,
    /// Frames shown since the buffers were created.
    shown: u32,
    size: [u32; 2],
    vsync: bool,
}

pub fn open(
    event_loop: &ActiveEventLoop,
    attributes: WindowAttributes,
    vsync: bool,
) -> Result<(Rc<Window>, Box<dyn Backend>), Error> {
    // The buffers cover the window; one more, for GDI, would only cost memory.
    let attributes = attributes.with_no_redirection_bitmap(true);
    let window = Rc::new(event_loop.create_window(attributes).map_err(window_error)?);
    let backend = Direct3d::new(&window, vsync)?;
    Ok((window, Box::new(backend)))
}

impl Direct3d {
    fn new(window: &Window, vsync: bool) -> Result<Self, Error> {
        let RawWindowHandle::Win32(handle) = window.window_handle().map_err(window_error)?.as_raw()
        else {
            return Err(window_error("it has no Win32 handle"));
        };
        let painter = Painter::new().map_err(renderer_error)?;
        let window = HWND(handle.hwnd.get() as *mut _);
        let chain = create_chain(&painter, window).map_err(renderer_error)?;
        Ok(Self {
            target: None,
            chain,
            painter,
            history: History::default(),
            shown: 0,
            size: [1; 2],
            vsync,
        })
    }

    fn create_buffers(&mut self) -> WindowsResult<()> {
        let [width, height] = self.size;
        self.target = None;
        self.painter.release_target();
        // SAFETY: nothing refers to the old buffers any more.
        unsafe {
            self.chain.ResizeBuffers(
                BUFFERS,
                width,
                height,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            )?;
        }
        self.history.clear();
        self.shown = 0;
        let mut target = None;
        // SAFETY: the buffer belongs to the device and can be drawn into. The
        // view follows the buffers as they take turns.
        unsafe {
            let buffer: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            self.painter
                .device()
                .CreateRenderTargetView(&buffer, None, Some(&mut target))?;
        }
        self.target = target;
        Ok(())
    }

    /// How many frames ago the buffer was drawn. A new one holds nothing until
    /// its first turn is over.
    fn age(&self) -> u32 {
        if self.shown < BUFFERS { 0 } else { BUFFERS }
    }

    fn show(&self, changed: &Region) -> WindowsResult<()> {
        let mut rects = Vec::from_iter(changed.rects().iter().map(|r| RECT {
            left: r.x() as i32,
            top: r.y() as i32,
            right: r.right() as i32,
            bottom: r.bottom() as i32,
        }));
        let parameters = DXGI_PRESENT_PARAMETERS {
            DirtyRectsCount: rects.len() as u32,
            pDirtyRects: rects.as_mut_ptr(),
            ..Default::default()
        };
        // SAFETY: `parameters` and the rectangles it points to outlive the call.
        unsafe {
            self.chain
                .Present1(self.vsync.into(), DXGI_PRESENT(0), &parameters)
        }
        .ok()
    }
}

fn create_chain(painter: &Painter, window: HWND) -> WindowsResult<IDXGISwapChain1> {
    let description = DXGI_SWAP_CHAIN_DESC1 {
        Width: 1,
        Height: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFERS,
        Scaling: DXGI_SCALING_NONE,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    };
    let device = painter.device();
    // SAFETY: the window outlives the chain: `Screen` drops the backend first.
    unsafe {
        let dxgi: IDXGIDevice1 = device.cast()?;
        // A frame shows what was true when the last one appeared, not earlier.
        dxgi.SetMaximumFrameLatency(1)?;
        let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
        let chain = factory.CreateSwapChainForHwnd(device, window, &description, None, None)?;
        // The window's mode is up to the application.
        let keep = DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES;
        factory.MakeWindowAssociation(window, keep)?;
        Ok(chain)
    }
}

fn is_lost(e: &windows::core::Error) -> bool {
    matches!(
        e.code(),
        DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET
    )
}

/// Anything may fail once the GPU is lost. That is left for `present` to tell.
fn unless_lost(result: WindowsResult<()>) -> Result<(), Error> {
    match result {
        Err(e) if !is_lost(&e) => Err(renderer_error(e)),
        _ => Ok(()),
    }
}

impl Backend for Direct3d {
    fn max_texture_side(&self) -> u32 {
        self.painter.max_texture_side()
    }

    fn draws_shapes(&self) -> bool {
        false
    }

    fn waits_for_display(&self) -> bool {
        true
    }

    fn resize(&mut self, size: [NonZeroU32; 2], scale: f32) -> Result<(), Error> {
        self.size = size.map(NonZeroU32::get);
        unless_lost(self.create_buffers())?;
        unless_lost(self.painter.resize(self.size, scale))
    }

    fn set_texture(&mut self, id: TextureId, upload: &Upload) -> Result<(), Error> {
        unless_lost(self.painter.set_texture(id, upload))
    }

    fn free_texture(&mut self, id: TextureId) {
        self.painter.free_texture(id);
    }

    fn begin(&mut self, damage: &Region) -> Result<Region, Error> {
        let stale = self.history.stale(*damage, self.age());
        // Clearing a whole buffer costs next to nothing, unlike most of one.
        let part = stale.filter(|area| !area.is_most_of(self.size));
        Ok(part.unwrap_or_else(|| Region::of_window(self.size)))
    }

    fn paints_over(&self) -> Option<u32> {
        Some(self.age())
    }

    fn draw(&mut self, batches: &Batches, background: Premultiplied) -> Result<(), Error> {
        let Some(target) = &self.target else {
            return Ok(());
        };
        unless_lost(self.painter.draw(target, batches, background))
    }

    fn read_pixels(&mut self) -> Result<Vec<u8>, Error> {
        // SAFETY: the chain has a first buffer, which is a texture.
        unsafe { self.chain.GetBuffer(0) }
            .and_then(|buffer| self.painter.read_pixels(&buffer))
            .map_err(renderer_error)
    }

    fn present(&mut self, changed: &Region) -> Result<Presented, Error> {
        match self.show(changed) {
            Ok(()) => {
                self.shown = self.shown.saturating_add(1);
                Ok(Presented::Shown)
            }
            Err(e) if is_lost(&e) => Ok(Presented::ContextLost),
            Err(e) => Err(renderer_error(e)),
        }
    }

    fn restore(self: Box<Self>, window: &Rc<Window>) -> Result<Box<dyn Backend>, Error> {
        let vsync = self.vsync;
        // A window can only have one chain of buffers at a time.
        drop(self);
        text::reset_atlas();
        Ok(Box::new(Self::new(window, vsync)?))
    }
}
