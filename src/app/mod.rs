//! The application: one window and its event loop.

#[cfg(feature = "accessibility")]
mod accessibility;
pub(crate) mod clipboard;
mod frame;
mod handler;
pub(crate) mod input;
pub(crate) mod keyboard;
mod redraws;
#[cfg(all(target_os = "linux", feature = "wayland"))]
mod text_input_v1;
mod window;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use winit::event_loop::EventLoop;
#[cfg(target_family = "wasm")]
use winit::platform::web::EventLoopExtWebSys;

use self::handler::{Handler, Wake};
use self::keyboard::KeyEvent;
pub use self::redraws::outline_redraws;
use crate::color::Color;
use crate::error::{Error, ErrorKind};
use crate::geometry::{Point, Size};
use crate::graphics::backend::Renderer;
use crate::reactive::sender;
use crate::tree::with_tree;
use crate::views::View;

#[cfg(feature = "testing")]
pub(crate) use self::frame::advance;

thread_local! {
    static QUIT: Cell<bool> = const { Cell::new(false) };
    static CAPTURE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Saves the next frame as a PNG file, for tests and documentation.
pub fn save_frame(path: impl Into<PathBuf>) {
    CAPTURE.set(Some(path.into()));
    with_tree(|t| t.frame_requested = true);
}

/// Closes the window once the current event is handled. Call it on the UI
/// thread.
pub fn quit() {
    QUIT.set(true);
}

type KeyHandler = Box<dyn Fn(&KeyEvent)>;

/// Where a window opens.
#[derive(Clone, Copy)]
pub(crate) enum Place {
    /// Wherever the window system puts it.
    System,
    At(Point),
    /// This far from the centre of the main display.
    Center(Point),
}

/// An application window showing one root view.
///
/// ```no_run
/// use ruthless::prelude::*;
///
/// fn main() -> Result<(), ruthless::Error> {
///     App::new("Counter").size(480.0, 320.0).run(|| {
///         let count = signal(0);
///         view! {
///             Column(padding: 24, gap: 16) {
///                 Text("Pressed {count} times")
///                 Button("Press", on_click: move || count.update(|c| *c += 1))
///             }
///         }
///     })
/// }
/// ```
pub struct App {
    pub(crate) title: String,
    pub(crate) size: Size,
    pub(crate) place: Place,
    pub(crate) scale: Option<f32>,
    pub(crate) resizable: bool,
    pub(crate) focused: bool,
    pub(crate) fullscreen: bool,
    background: Option<Color>,
    max_fps: Option<f32>,
    pub(crate) vsync: bool,
    pub(crate) renderer: Renderer,
    on_key: Option<KeyHandler>,
}

impl App {
    /// An application whose window has this title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            size: Size::new(800.0, 600.0),
            place: Place::System,
            scale: None,
            resizable: true,
            focused: true,
            fullscreen: false,
            background: None,
            max_fps: None,
            vsync: true,
            renderer: Renderer::default(),
            on_key: None,
        }
    }

    /// The initial window size in logical pixels.
    pub fn size(self, width: f32, height: f32) -> Self {
        Self {
            size: Size::new(width, height),
            ..self
        }
    }

    /// Where the window opens, in physical pixels.
    pub fn position(self, x: f32, y: f32) -> Self {
        Self {
            place: Place::At(Point::new(x, y)),
            ..self
        }
    }

    /// Opens the window in the middle of the main display, moved by `dx` and
    /// `dy` physical pixels. Several windows can be laid out around it.
    pub fn centered(self, dx: f32, dy: f32) -> Self {
        Self {
            place: Place::Center(Point::new(dx, dy)),
            ..self
        }
    }

    /// Whether the window takes the keyboard when it opens.
    pub fn focused(self, focused: bool) -> Self {
        Self { focused, ..self }
    }

    /// Physical pixels per logical pixel, in place of the system's setting.
    /// Use 1.0 for a design drawn for one panel, so its pixels map exactly.
    pub fn scale(self, scale: f32) -> Self {
        Self {
            scale: Some(scale),
            ..self
        }
    }

    /// Whether the user can change the size of the window. They can by default.
    pub fn resizable(self, resizable: bool) -> Self {
        Self { resizable, ..self }
    }

    /// The most frames drawn per second while something moves. Without it
    /// animations run at the display's rate. CPU use falls in proportion.
    pub fn max_fps(self, fps: f32) -> Self {
        Self {
            max_fps: Some(fps.max(1.0)),
            ..self
        }
    }

    /// Whether frames wait for the display. On by default; without it frames
    /// are timed by the clock and may tear. Turn it off for measurements in a
    /// window that is out of sight, which the system may slow down.
    pub fn vsync(self, vsync: bool) -> Self {
        Self { vsync, ..self }
    }

    /// What draws the window: the GPU, or the processor.
    pub fn renderer(self, renderer: Renderer) -> Self {
        Self { renderer, ..self }
    }

    /// Receives the keys that no view used; see [`Styled::on_key`](crate::Styled::on_key).
    pub fn on_key(self, f: impl Fn(&KeyEvent) + 'static) -> Self {
        Self {
            on_key: Some(Box::new(f)),
            ..self
        }
    }

    /// Covers the whole screen, without decorations.
    pub fn fullscreen(self, fullscreen: bool) -> Self {
        Self { fullscreen, ..self }
    }

    /// The window colour behind all views. Must be opaque. Defaults to the
    /// theme's background colour.
    pub fn background(self, color: Color) -> Self {
        Self {
            background: Some(color),
            ..self
        }
    }

    /// Opens the window, builds the root view and runs until it is closed.
    ///
    /// In a browser the window is a canvas added to the page, whose style sheet
    /// sets its size, and this returns at once.
    ///
    /// # Panics
    ///
    /// If it draws with OpenGL and the display offers no configuration with 8
    /// bits per colour.
    ///
    /// Environment variables for development:
    /// - `RUTHLESS_DEBUG_DAMAGE=1` logs the region repainted each frame.
    /// - `RUTHLESS_SCREENSHOT=file.png` saves a frame and exits; which frame is
    ///   set by `RUTHLESS_SCREENSHOT_FRAME` (default 1).
    pub fn run<V: View>(self, root: impl FnOnce() -> V + 'static) -> Result<(), Error> {
        let event_loop = EventLoop::<Wake>::with_user_event()
            .build()
            .map_err(|e| Error::new(ErrorKind::EventLoop, e))?;
        let proxy = event_loop.create_proxy();
        sender::on_send(move || {
            // Fails once the event loop is gone, and nobody is left to wake.
            let _ = proxy.send_event(Wake);
        });
        let handler = Handler::new(self, Box::new(move || root().node()));
        #[cfg(target_family = "wasm")]
        {
            event_loop.spawn_app(handler);
            Ok(())
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let mut handler = handler;
            event_loop
                .run_app(&mut handler)
                .map_err(|e| Error::new(ErrorKind::EventLoop, e))?;
            handler.error.map_or(Ok(()), Err)
        }
    }
}
