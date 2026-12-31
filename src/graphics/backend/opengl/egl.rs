//! `EGL_EXT_buffer_age` and `EGL_KHR_partial_update`. A driver may offer either
//! or both; glutin only knows the first.

use std::ffi::c_void;

use glutin::api::egl::display::Display as EglDisplay;
use glutin::display::{AsRawDisplay, Display, GetDisplayExtensions, GlDisplay, RawDisplay};
use glutin::surface::{AsRawSurface, RawSurface, Surface, WindowSurface};

use super::native::from_bottom;
use crate::graphics::region::Region;

/// Both extensions give it the same value.
const EGL_BUFFER_AGE: i32 = 0x313D;

type SetDamageRegion =
    unsafe extern "system" fn(*const c_void, *const c_void, *mut i32, i32) -> u32;

pub struct BufferAge {
    display: EglDisplay,
    raw_display: *const c_void,
    raw_surface: *const c_void,
    /// Tells the GPU which part of the buffer to load, before any drawing.
    set_damage_region: Option<SetDamageRegion>,
}

impl BufferAge {
    /// `None` where the age is not known. The surface must outlive it.
    pub fn new(display: &Display, surface: &Surface<WindowSurface>) -> Option<Self> {
        #[allow(irrefutable_let_patterns, reason = "EGL may be the only one built in")]
        let (Display::Egl(egl), RawDisplay::Egl(raw_display), RawSurface::Egl(raw_surface)) =
            (display, display.raw_display(), surface.raw_surface())
        else {
            return None;
        };
        let extensions = egl.extensions();
        let partial = extensions.contains("EGL_KHR_partial_update");
        if !partial && !extensions.contains("EGL_EXT_buffer_age") {
            return None;
        }
        let address = if partial {
            egl.get_proc_address(c"eglSetDamageRegionKHR")
        } else {
            std::ptr::null()
        };
        // SAFETY: null becomes `None`; otherwise the display offers the
        // extension, which gives the function this signature.
        let set_damage_region =
            unsafe { std::mem::transmute::<*const c_void, Option<SetDamageRegion>>(address) };
        Some(Self {
            display: egl.clone(),
            raw_display,
            raw_surface,
            set_damage_region,
        })
    }

    pub fn get(&self) -> u32 {
        let mut age = 0;
        // SAFETY: the display and the surface are alive and the surface is
        // current; `age` has room for the one value written.
        let known = unsafe {
            self.display.egl().QuerySurface(
                self.raw_display,
                self.raw_surface,
                EGL_BUFFER_AGE,
                &mut age,
            )
        };
        if known == 0 { 0 } else { age.max(0) as u32 }
    }

    /// To be called once per frame, after `get` and before any drawing.
    pub fn keep_outside(&self, area: &Region, height: u32) {
        let Some(set_damage_region) = self.set_damage_region else {
            return;
        };
        let mut rects: Vec<[i32; 4]> = area
            .rects()
            .iter()
            .map(|r| from_bottom(r, height))
            .collect();
        let count = rects.len() as i32;
        // SAFETY: as in `get`; `rects` holds four numbers for each of
        // the `count` rectangles.
        let done = unsafe {
            set_damage_region(
                self.raw_display,
                self.raw_surface,
                rects.as_mut_ptr().cast(),
                count,
            )
        };
        if done == 0 {
            log::warn!("eglSetDamageRegionKHR failed; the whole buffer is loaded");
        }
    }
}
