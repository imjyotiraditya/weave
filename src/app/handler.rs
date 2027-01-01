//! What happens on each event of the window system.

use std::path::PathBuf;
use std::time::Duration;

use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{
    ElementState, Ime, MouseButton, MouseScrollDelta, StartCause, Touch, TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::ModifiersState;
use winit::window::WindowId;

use crate::app::frame::advance;
use crate::app::input::{Input, WHEEL_LINE};
use crate::app::keyboard::{Compose, KeyEvent, Preedit, compose, send_key, typing_area};
use crate::app::window::Screen;
use crate::app::{App, CAPTURE, QUIT};
use crate::error::Error;
use crate::geometry::Point;
use crate::graphics::backend::Presented;
use crate::graphics::region::Region;
use crate::reactive::{Scope, batch, sender, timer};
use crate::theme::theme;
use crate::tree::{NodeId, show, with_tree};

/// Longest frame step fed to animations, so a stall does not make them jump.
const MAX_FRAME_STEP: f32 = 0.1;

/// Pause after an animation frame that left the screen as it was.
const UNSEEN_FRAME: Duration = Duration::from_millis(8);

/// Tells the event loop that another thread has sent a value.
#[derive(Debug)]
pub struct Wake;

type Root = Box<dyn FnOnce() -> NodeId>;

pub struct Handler {
    app: App,
    root: Option<Root>,
    screen: Option<Screen>,
    /// Covered or minimised, so nothing is drawn.
    hidden: bool,
    input: Input,
    cursor: Point,
    mouse_down: bool,
    modifiers: ModifiersState,
    /// The touch being tracked; further fingers are ignored.
    touch: Option<u64>,
    last_frame: Option<Instant>,
    /// When the next frame is due, while the frame rate is limited.
    next_frame: Option<Instant>,
    /// Something changed since the last frame.
    wants_frame: bool,
    /// Whether the application asked for the coming redraw, not the system.
    asked: bool,
    debug_damage: bool,
    screenshot: Option<PathBuf>,
    screenshot_frame: u32,
    frames: u32,
    pub error: Option<Error>,
}

impl Handler {
    pub fn new(app: App, root: Root) -> Self {
        let screenshot_frame = std::env::var("RUTHLESS_SCREENSHOT_FRAME").ok();
        Self {
            app,
            root: Some(root),
            screen: None,
            hidden: false,
            input: Input::default(),
            cursor: Point::ZERO,
            mouse_down: false,
            modifiers: ModifiersState::empty(),
            touch: None,
            last_frame: None,
            next_frame: None,
            wants_frame: false,
            asked: false,
            debug_damage: std::env::var_os("RUTHLESS_DEBUG_DAMAGE").is_some(),
            screenshot: std::env::var_os("RUTHLESS_SCREENSHOT").map(PathBuf::from),
            screenshot_frame: screenshot_frame.and_then(|v| v.parse().ok()).unwrap_or(1),
            frames: 0,
            error: None,
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: Error) {
        log::error!("{error}");
        self.error = Some(error);
        event_loop.exit();
    }

    /// Stops drawing, or starts again with everything on the window.
    fn hide(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.asked = false;
        if let Some(screen) = &self.screen
            && !hidden
        {
            screen.window.request_redraw();
        }
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let now = Instant::now();
        let exposed = !std::mem::take(&mut self.asked);
        let dt = self
            .last_frame
            .take()
            .map_or(0.0, |t| now.duration_since(t).as_secs_f32())
            .min(MAX_FRAME_STEP);
        self.next_frame = screen.frame_interval(self.app.max_fps).map(|interval| {
            // Counted from when this frame was due, so the rate stays exact.
            let due = self.next_frame.unwrap_or(now) + interval;
            if due > now { due } else { now + interval }
        });

        let moving = advance(&mut self.input, dt, screen.viewport());
        let theme = theme();
        let updated = Instant::now();

        self.frames += 1;
        let last = self.frames >= self.screenshot_frame && self.screenshot.is_some();
        let capture = match CAPTURE.take() {
            None if last => self.screenshot.take(),
            path => path,
        };
        screen.type_at(typing_area());
        #[cfg(feature = "accessibility")]
        screen.tell(&self.app.title);
        let background = self.app.background.unwrap_or(theme.colors.background);
        let damage = with_tree(|t| {
            t.frame_requested = !t.scrolled.is_empty();
            let exposed = exposed || capture.is_some();
            screen.draw(t, &theme, background, exposed)
        });
        let damage = match damage {
            Ok(damage) => damage,
            Err(e) => return self.fail(event_loop, e),
        };
        if let Some(path) = capture
            && let Err(e) = screen.save(&path)
        {
            return self.fail(event_loop, e);
        }
        if last {
            event_loop.exit();
        }
        let drawn = Instant::now();
        let shown = damage.as_ref().map(|damage| screen.present(damage));
        if self.debug_damage {
            log_frame(damage.as_ref(), [now, updated, drawn]);
        }
        if moving || self.screenshot.is_some() {
            self.last_frame = Some(now);
            self.wants_frame = true;
            // A swap waits for the display. Without one, wait here instead of
            // spinning through frames that change nothing.
            if damage.is_none() && self.next_frame.is_none() {
                self.next_frame = Some(now + UNSEEN_FRAME);
            }
        }
        match shown {
            None | Some(Ok(Presented::Shown)) => {}
            Some(Ok(Presented::ContextLost)) => self.restore(event_loop),
            Some(Err(e)) => self.fail(event_loop, e),
        }
    }

    /// When the next frame can be drawn, if one is needed.
    fn frame_due(&mut self) -> Option<Instant> {
        self.wants_frame |= with_tree(|t| std::mem::take(&mut t.frame_requested));
        let shows = self.screen.is_some() && !self.hidden;
        (shows && self.wants_frame).then(|| self.next_frame.unwrap_or_else(Instant::now))
    }

    /// Draws a frame, or asks the window system to say when.
    fn start_frame(&mut self, event_loop: &ActiveEventLoop) {
        self.wants_frame = false;
        self.asked = true;
        // Windows has nothing to say about it, and its message takes time.
        if cfg!(windows) {
            self.frame(event_loop);
            exit_if_asked(event_loop);
        } else if let Some(screen) = &self.screen {
            screen.window.request_redraw();
        }
    }

    fn restore(&mut self, event_loop: &ActiveEventLoop) {
        log::warn!("the GPU was reset; starting again on it");
        match self.screen.take().map(Screen::restore) {
            Some(Ok(screen)) => self.screen = Some(screen),
            Some(Err(e)) => self.fail(event_loop, e),
            None => {}
        }
    }
}

/// Whether it is minimised, or not laid out yet.
fn has_no_size(screen: &Screen) -> bool {
    let size = screen.window.inner_size();
    size.width == 0 || size.height == 0
}

/// Called after each event and each frame.
fn exit_if_asked(event_loop: &ActiveEventLoop) {
    if QUIT.get() {
        event_loop.exit();
    }
}

/// `times` are those of the start, the end of the update and the end of the
/// drawing.
fn log_frame(damage: Option<&Region>, times: [Instant; 3]) {
    let [start, updated, drawn] = times;
    let rects = damage.map(Region::rects).unwrap_or_default();
    let rects = rects
        .iter()
        .map(|r| format!("{}x{} at {},{}", r.width(), r.height(), r.x(), r.y()));
    eprintln!(
        "ruthless: update {:?}, draw {:?}, present {:?} for [{}]",
        updated - start,
        drawn - updated,
        drawn.elapsed(),
        Vec::from_iter(rects).join("; ")
    );
}

impl ApplicationHandler<Wake> for Handler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        #[cfg(feature = "clipboard")]
        super::clipboard::connect(event_loop);
        match Screen::open(event_loop, &self.app) {
            Ok(screen) => {
                // A canvas gets its size only after it is on the page.
                self.hidden = has_no_size(&screen);
                self.screen = Some(screen);
            }
            Err(e) => return self.fail(event_loop, e),
        }
        if let Some(build) = self.root.take() {
            Scope::root().run(|| show(build));
        }
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, _: StartCause) {
        timer::run_due(Instant::now());
        exit_if_asked(event_loop);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _: Wake) {
        // A frame that is on its way applies whatever arrives until then.
        if !self.asked {
            sender::apply_sent();
        }
        exit_if_asked(event_loop);
    }

    /// Starts a frame if one is needed and the frame rate limit allows it, and
    /// sleeps until something is due.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.frame_due().is_some_and(|due| due <= Instant::now()) {
            self.start_frame(event_loop);
        }
        let next = if event_loop.exiting() {
            // Otherwise it would end only when the next event arrives.
            Some(Instant::now())
        } else {
            self.frame_due().into_iter().chain(timer::next_due()).min()
        };
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(screen) = &mut self.screen {
            screen.type_at(None);
        }
        #[cfg(feature = "clipboard")]
        super::clipboard::disconnect();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        #[cfg(feature = "accessibility")]
        if let Some(screen) = &mut self.screen {
            screen.accessibility.follow(&screen.window, &event);
        }
        self.handle(event_loop, event);
        exit_if_asked(event_loop);
    }
}

impl Handler {
    fn handle(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Err(e) = screen.resize() {
                    return self.fail(event_loop, e);
                }
                let minimised = has_no_size(screen);
                if minimised != self.hidden {
                    self.hide(minimised);
                }
            }
            WindowEvent::Occluded(occluded) => {
                self.hide(occluded);
                sender::apply_sent();
            }
            WindowEvent::RedrawRequested if self.hidden => {}
            WindowEvent::RedrawRequested => self.frame(event_loop),
            WindowEvent::Focused(true) => {
                screen.forget_typing();
                screen.window.request_redraw();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } => self.key(event),
            WindowEvent::Ime(event) => batch(|| input_method(event)),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = screen.logical(position);
                if self.mouse_down {
                    self.input.pointer_move(self.cursor);
                } else {
                    self.input.hover(Some(self.cursor));
                }
            }
            WindowEvent::CursorLeft { .. } => self.input.hover(None),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    self.mouse_down = true;
                    self.input.pointer_down(self.cursor);
                }
                ElementState::Released => {
                    self.mouse_down = false;
                    self.input.pointer_up(self.cursor);
                    self.input.hover(Some(self.cursor));
                }
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let distance = match delta {
                    MouseScrollDelta::LineDelta(x, y) => Point::new(x * WHEEL_LINE, y * WHEEL_LINE),
                    MouseScrollDelta::PixelDelta(p) => screen.logical(p),
                };
                self.input.wheel(self.cursor, distance);
            }
            WindowEvent::Touch(touch) => {
                let pos = screen.logical(touch.location);
                self.touch(touch, pos);
            }
            _ => {}
        }
    }

    fn key(&self, event: winit::event::KeyEvent) {
        let text = event.text.map(|text| text.as_str().to_owned());
        let event = KeyEvent {
            key: event.logical_key,
            text: text.unwrap_or_default(),
            pressed: event.state == ElementState::Pressed,
            repeat: event.repeat,
            modifiers: self.modifiers,
        };
        batch(|| {
            if !send_key(&event)
                && let Some(f) = &self.app.on_key
            {
                f(&event);
            }
        });
    }

    /// Follows the first finger; others that join it do nothing.
    fn touch(&mut self, touch: Touch, pos: Point) {
        match touch.phase {
            TouchPhase::Started if self.touch.is_none() => {
                self.touch = Some(touch.id);
                self.input.pointer_down(pos);
            }
            _ if self.touch != Some(touch.id) => {}
            TouchPhase::Started => {}
            TouchPhase::Moved => self.input.pointer_move(pos),
            TouchPhase::Ended => {
                self.touch = None;
                self.input.pointer_up(pos);
            }
            TouchPhase::Cancelled => {
                self.touch = None;
                self.input.pointer_cancel(pos);
            }
        }
    }
}

fn input_method(event: Ime) {
    match event {
        Ime::Enabled => {}
        Ime::Preedit(text, caret) => {
            let caret = caret.map_or(text.len(), |(_, end)| end);
            compose(Compose::Show(Preedit {
                text,
                caret,
                ..Preedit::default()
            }));
        }
        Ime::Commit(text) => {
            send_key(&KeyEvent::composed(text));
        }
        Ime::Disabled => compose(Compose::Show(Preedit::default())),
    }
}
