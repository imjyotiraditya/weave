//! The window and the frames drawn on it.

#[cfg(all(target_os = "linux", feature = "wayland"))]
use std::cell::OnceCell;
use std::num::NonZeroU32;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
#[cfg(target_family = "wasm")]
use winit::platform::web::WindowAttributesExtWebSys;
use winit::window::{Fullscreen, ImePurpose, Window, WindowAttributes};

#[cfg(feature = "accessibility")]
use crate::app::accessibility::Accessibility;
use crate::app::keyboard::TypingArea;
use crate::app::redraws::Outlines;
#[cfg(all(target_os = "linux", feature = "wayland"))]
use crate::app::text_input_v1::TextInput;
use crate::app::{App, Place};
use crate::color::Color;
use crate::error::Error;
use crate::geometry::{Point, Size};
use crate::graphics::backend::{self, Backend, Presented};
use crate::graphics::batch::Batches;
use crate::graphics::drawn::Drawn;
use crate::graphics::image::Images;
use crate::graphics::mesh::ATLAS;
use crate::graphics::region::Region;
use crate::graphics::scene::Scene;
use crate::text;
use crate::theme::Theme;
use crate::tree::{Tree, invalidate_all};

/// Frames per second where the display does not tell its rate.
const USUAL_RATE: f32 = 60.0;

/// A window that can be drawn to.
///
/// Dropped from top to bottom: the backend needs the window.
pub(crate) struct Screen {
    backend: Box<dyn Backend>,
    #[cfg(feature = "accessibility")]
    pub accessibility: Accessibility,
    pub window: Rc<Window>,
    scene: Scene,
    batches: Batches,
    drawn: Drawn,
    outlines: Outlines,
    size: [u32; 2],
    scale: f32,
    /// What the input method was last told.
    typing: Option<TypingArea>,
    /// Connected when text is first typed.
    #[cfg(all(target_os = "linux", feature = "wayland"))]
    text_input: OnceCell<Option<TextInput>>,
    /// Overrides the window's own scale.
    fixed_scale: Option<f32>,
    vsync: bool,
    /// Nothing has been drawn at this size yet.
    fresh: bool,
}

fn scene(backend: &dyn Backend) -> Scene {
    Scene::new(
        Images::new(backend.max_texture_side()),
        backend.draws_shapes(),
    )
}

fn attributes(event_loop: &ActiveEventLoop, app: &App) -> WindowAttributes {
    let mut attributes = Window::default_attributes()
        .with_title(&app.title)
        .with_resizable(app.resizable)
        .with_active(app.focused)
        // Screen readers have to know the window before it shows.
        .with_visible(cfg!(not(feature = "accessibility")));
    #[cfg(target_family = "wasm")]
    {
        attributes = attributes.with_append(true);
    }
    // The page decides where its canvas is and how large.
    if cfg!(target_family = "wasm") {
        return attributes;
    }
    let monitor = event_loop.primary_monitor();
    let (width, height) = (app.size.width, app.size.height);
    attributes = match app.scale {
        Some(k) => attributes.with_inner_size(PhysicalSize::new(width * k, height * k)),
        None => attributes.with_inner_size(LogicalSize::new(width, height)),
    };
    let corner = match app.place {
        Place::System => None,
        Place::At(p) => Some(p),
        Place::Center(by) => monitor.map(|m| {
            let scale = app.scale.unwrap_or(m.scale_factor() as f32);
            let (at, size) = (m.position(), m.size());
            Point::new(
                at.x as f32 + (size.width as f32 - width * scale) / 2.0 + by.x,
                at.y as f32 + (size.height as f32 - height * scale) / 2.0 + by.y,
            )
        }),
    };
    if let Some(p) = corner {
        attributes = attributes.with_position(PhysicalPosition::new(p.x, p.y));
    }
    if app.fullscreen {
        attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
    }
    attributes
}

impl Screen {
    pub fn open(event_loop: &ActiveEventLoop, app: &App) -> Result<Self, Error> {
        let attributes = attributes(event_loop, app);
        let (window, backend) = backend::open(app, event_loop, attributes)?;
        #[cfg(feature = "accessibility")]
        let accessibility = Accessibility::new(event_loop, &window);
        #[cfg(feature = "accessibility")]
        window.set_visible(true);
        let mut screen = Self {
            scene: scene(&*backend),
            batches: Batches::new(backend.draws_shapes()),
            drawn: Drawn::default(),
            outlines: Outlines::default(),
            backend,
            #[cfg(feature = "accessibility")]
            accessibility,
            window,
            size: [1; 2],
            scale: 1.0,
            typing: None,
            #[cfg(all(target_os = "linux", feature = "wayland"))]
            text_input: OnceCell::new(),
            fixed_scale: app.scale,
            vsync: app.vsync,
            fresh: true,
        };
        screen.resize()?;
        Ok(screen)
    }

    /// Starts again in the same window after the context was lost.
    pub fn restore(self) -> Result<Self, Error> {
        let backend = self.backend.restore(&self.window)?;
        let mut screen = Self {
            scene: scene(&*backend),
            backend,
            ..self
        };
        screen.resize()?;
        Ok(screen)
    }

    /// Follows the size and scale of the window.
    pub fn resize(&mut self) -> Result<(), Error> {
        let size = self.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            // Minimised.
            return Ok(());
        };
        self.size = [size.width, size.height];
        self.scale = self
            .fixed_scale
            .unwrap_or(self.window.scale_factor() as f32);
        self.fresh = true;
        text::set_scale(self.scale);
        self.backend.resize([width, height], self.scale)?;
        self.scene.resize(self.viewport(), self.scale);
        invalidate_all();
        Ok(())
    }

    /// Draws what changed and returns it in physical pixels, or `None` if the
    /// window already shows everything.
    ///
    /// `exposed` asks for a frame even when nothing changed.
    pub fn draw(
        &mut self,
        tree: &mut Tree,
        theme: &Theme,
        background: Color,
        exposed: bool,
    ) -> Result<Option<Region>, Error> {
        let damage = self.scene.update(tree, theme, background);
        let damage = damage.to_pixels(self.scale, self.scene.viewport());
        let now = Instant::now();
        let damage = self.outlines.follow(damage, now);
        tree.frame_requested |= !self.outlines.is_empty();
        self.upload_textures()?;
        let exposed = std::mem::take(&mut self.fresh) || exposed;
        if damage.is_empty() && !exposed {
            return Ok(None);
        }
        let stale = self.backend.begin(&damage)?;
        self.batches.reset();
        let background = self.scene.background();
        let whole = stale.covers_window(self.size);
        let age = self.backend.paints_over().filter(|_| whole);
        let marks = age.and_then(|age| {
            let window = self.scene.viewport();
            self.drawn.marks(age, background, window)
        });
        for rect in stale.rects() {
            let rect = rect.scale(1.0 / self.scale);
            match marks {
                Some(marks) => self.batches.paint_over(rect, marks, background, self.scale),
                None => self.batches.clear(rect),
            }
            self.scene.draw(tree, rect, &mut self.batches);
            self.outlines.draw(rect, self.scale, now, &mut self.batches);
        }
        self.backend.draw(&self.batches, background)?;
        if whole {
            self.drawn.add_whole(&mut self.batches, background);
        } else {
            self.drawn.add_part();
        }
        Ok(Some(if exposed {
            Region::of_window(self.size)
        } else {
            damage
        }))
    }

    fn upload_textures(&mut self) -> Result<(), Error> {
        let glyphs = text::take_upload().map(|upload| (ATLAS, upload));
        let images = self.scene.images.take_pending();
        for (id, upload) in glyphs.into_iter().chain(images) {
            self.backend.set_texture(id, &upload)?;
        }
        for id in self.scene.images.take_freed() {
            self.backend.free_texture(id);
        }
        Ok(())
    }

    /// Saves the frame that was drawn and not yet shown.
    pub fn save(&mut self, path: &Path) -> Result<(), Error> {
        let pixels = self.backend.read_pixels()?;
        let [width, height] = self.size;
        let format = image::ColorType::Rgba8;
        if let Err(e) = image::save_buffer(path, &pixels, width, height, format) {
            log::error!("cannot save {}: {e}", path.display());
        }
        Ok(())
    }

    /// Shows the frame; `changed` is in physical pixels.
    pub fn present(&mut self, changed: &Region) -> Result<Presented, Error> {
        // On Wayland the next redraw then waits until the window is visible.
        self.window.pre_present_notify();
        self.backend.present(changed)
    }

    /// Tells the input method, such as a keyboard on the screen, where text is
    /// typed, or that none is.
    pub fn type_at(&mut self, area: Option<TypingArea>) {
        #[cfg(all(target_os = "linux", feature = "wayland"))]
        {
            if area.is_some() {
                self.text_input
                    .get_or_init(|| TextInput::connect(&self.window));
            }
            if let Some(Some(text_input)) = self.text_input.get_mut() {
                // From logical pixels to those of the surface.
                let scale = self.scale / self.window.scale_factor() as f32;
                text_input.type_at(area.as_ref(), scale);
            }
        }
        let before = std::mem::replace(&mut self.typing, area.clone());
        if self.typing == before {
            return;
        }
        if let Some(TypingArea { caret, secret, .. }) = area {
            let caret = caret.scale(self.scale);
            let position = PhysicalPosition::new(caret.x(), caret.y());
            let size = PhysicalSize::new(caret.width(), caret.height());
            self.window.set_ime_cursor_area(position, size);
            self.window.set_ime_purpose(if secret {
                ImePurpose::Password
            } else {
                ImePurpose::Normal
            });
        }
        if area.is_some() != before.is_some() {
            self.window.set_ime_allowed(area.is_some());
        }
    }

    /// Tells the input method again, which may have served another window.
    pub fn forget_typing(&mut self) {
        self.typing = None;
        #[cfg(all(target_os = "linux", feature = "wayland"))]
        if let Some(Some(text_input)) = self.text_input.get_mut() {
            text_input.forget();
        }
    }

    /// Tells screen readers what the window shows.
    #[cfg(feature = "accessibility")]
    pub fn tell(&mut self, title: &str) {
        self.accessibility.update(title, self.scale);
    }

    /// Time between frames, unless waiting for the display sets the rate.
    pub fn frame_interval(&self, max_fps: Option<f32>) -> Option<Duration> {
        let waits = self.vsync && self.backend.waits_for_display();
        if waits && max_fps.is_none() {
            return None;
        }
        let display = self
            .window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .map_or(USUAL_RATE, |mhz| mhz as f32 / 1000.0);
        let fps = max_fps.map_or(display, |max| max.min(display));
        let limited = !waits || fps < display - 1.0;
        limited.then(|| Duration::from_secs_f32(1.0 / fps))
    }

    /// The window in logical pixels.
    pub fn viewport(&self) -> Size {
        let [width, height] = self.size.map(|side| side as f32 / self.scale);
        Size::new(width, height)
    }

    pub fn logical(&self, p: PhysicalPosition<f64>) -> Point {
        Point::new(p.x as f32 / self.scale, p.y as f32 / self.scale)
    }
}
