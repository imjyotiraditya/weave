//! Running an interface without a window or a GPU, to test what it shows and
//! what each frame costs.
//!
//! ```
//! use ruthless::prelude::*;
//! use ruthless::testing::TestWindow;
//!
//! let on = signal(false);
//! let lamp = move || if on.get() { Color::WHITE } else { Color::BLACK };
//! let mut window = TestWindow::new(200, 100, move || view! {
//!     Column(padding: 10) {
//!         Stack(size: 50, background: lamp, on_click: move || on.set(true))
//!     }
//! });
//! window.frame(0.0);
//! window.click(20.0, 20.0);
//! let cost = window.frame(0.016);
//! assert!(cost.repainted_pixels <= 52 * 52);
//! assert_eq!(window.frame(0.016).draw_calls, 0);
//! ```

use web_time::Instant;

use crate::app::input::Input;
use crate::app::keyboard::{Compose, KeyEvent, Preedit, compose, send_key};
use crate::app::{advance, clipboard};
use crate::geometry::{Point, Rect, Size};
use crate::graphics::batch::Batches;
use crate::graphics::image::Images;
use crate::graphics::mesh::ATLAS;
use crate::graphics::raster::{Raster, Target, Used, UsedHistory, to_rgba};
use crate::graphics::region::{History, Region};
use crate::graphics::scene::Scene;
use crate::reactive::{Scope, batch, timer};
use crate::text;
use crate::theme::theme;
use crate::tree::{invalidate_all, show, with_tree};
use crate::views::View;
use crate::{Key, Modifiers};

/// What drawing one frame takes. All zero if nothing changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameCost {
    /// Pixels drawn again.
    pub repainted_pixels: u64,
    /// Calls to the GPU.
    pub draw_calls: usize,
    /// Triangles sent to the GPU, in bytes.
    pub geometry_bytes: usize,
    /// Glyphs and images sent to the GPU, in bytes.
    pub texture_bytes: usize,
}

struct Buffer {
    pixels: Vec<u32>,
    /// The frame it was last drawn in.
    drawn: Option<u32>,
}

/// A window that exists only in memory. A thread can have one at a time.
pub struct TestWindow {
    scene: Scene,
    input: Input,
    batches: Batches,
    history: History,
    used: UsedHistory,
    /// In physical pixels.
    size: [u32; 2],
    scale: f32,
    raster: Raster,
    /// The buffers a window system would cycle through; empty unless asked for.
    buffers: Vec<Buffer>,
    frames: u32,
    /// Nothing was drawn at this size yet.
    resized: bool,
    scope: Scope,
}

impl TestWindow {
    /// Builds the view `root` for a window of this size at scale 1.
    pub fn new<V: View>(width: u32, height: u32, root: impl FnOnce() -> V) -> Self {
        let mut scene = Scene::new(Images::new(8192), false);
        text::set_scale(1.0);
        text::reset_atlas();
        clipboard::connect_memory();
        scene.resize(Size::new(width as f32, height as f32), 1.0);
        let scope = Scope::root().child();
        scope.run(|| show(|| root().node()));
        Self {
            scene,
            input: Input::default(),
            batches: Batches::default(),
            history: History::default(),
            used: UsedHistory::default(),
            size: [width, height],
            scale: 1.0,
            raster: Raster::default(),
            buffers: Vec::new(),
            frames: 0,
            resized: false,
            scope,
        }
    }

    /// Also draws every frame, in software, the way a window system with
    /// `count` buffers has it drawn: into the oldest one, and only what
    /// changed since that was shown.
    pub fn with_buffers(mut self, count: usize) -> Self {
        // Nothing recorded for a GPU can be used.
        self.scene = Scene::new(Images::new(8192), true);
        self.batches = Batches::new(true);
        self.scene.resize(self.viewport().size, self.scale);
        text::reset_atlas();
        invalidate_all();
        let pixels = self.empty_pixels();
        self.buffers.resize_with(count, || Buffer {
            pixels: pixels.clone(),
            drawn: None,
        });
        self
    }

    fn empty_pixels(&self) -> Vec<u32> {
        let [width, height] = self.size.map(|side| side as usize);
        vec![0; width * height]
    }

    /// Gives the window another size in physical pixels, and `scale` of them
    /// to a logical pixel.
    pub fn resize(&mut self, width: u32, height: u32, scale: f32) {
        self.size = [width, height];
        self.resized = true;
        self.scale = scale;
        text::set_scale(scale);
        self.scene.resize(self.viewport().size, scale);
        invalidate_all();
        self.history.clear();
        let pixels = self.empty_pixels();
        for buffer in &mut self.buffers {
            buffer.pixels.clone_from(&pixels);
            buffer.drawn = None;
        }
    }

    /// The window in logical pixels.
    fn viewport(&self) -> Rect {
        let [width, height] = self.size.map(|side| side as f32 / self.scale);
        Rect::new(0.0, 0.0, width, height)
    }

    /// Advances to a frame `dt` seconds after the last one and draws it. Timers
    /// go by the real time.
    pub fn frame(&mut self, dt: f32) -> FrameCost {
        let viewport = self.viewport();
        let window = viewport.scale(self.scale).round_out();
        timer::run_due(Instant::now());
        advance(&mut self.input, dt, viewport.size);
        let theme = theme();
        let background = theme.colors.background;
        let damage = with_tree(|t| self.scene.update(t, &theme, background));
        let damage = damage.to_pixels(self.scale, viewport);
        let mut cost = FrameCost {
            texture_bytes: self.take_textures(),
            ..FrameCost::default()
        };
        if damage.is_empty() && !std::mem::take(&mut self.resized) {
            return cost;
        }
        self.frames += 1;
        let age = match self.buffers.last() {
            Some(buffer) => buffer.drawn.map_or(0, |drawn| self.frames - drawn),
            None => 1,
        };
        let stale = self.history.stale(damage, age);
        let stale = stale.unwrap_or_else(|| Region::from(window));
        self.collect(&stale);
        let batches = &self.batches;
        cost.repainted_pixels = stale
            .rects()
            .iter()
            .map(|r| (r.width() * r.height()) as u64)
            .sum();
        cost.draw_calls = batches.commands.len();
        cost.geometry_bytes =
            size_of_val(&batches.vertices[..]) + size_of_val(&batches.indices[..]);
        if let Some(mut buffer) = self.buffers.pop() {
            let mut used = self.used.take(age);
            self.draw(&mut buffer.pixels, &mut used);
            self.used.add(used);
            buffer.drawn = Some(self.frames);
            self.buffers.insert(0, buffer);
        }
        cost
    }

    /// The window as RGBA rows, top row first. Empty without
    /// [`with_buffers`](Self::with_buffers).
    pub fn pixels(&self) -> Vec<u8> {
        let shown = self.buffers.first();
        shown.map_or_else(Vec::new, |b| to_rgba(&b.pixels))
    }

    /// The window drawn from nothing, which must look like
    /// [`pixels`](Self::pixels).
    pub fn redrawn_pixels(&mut self) -> Vec<u8> {
        let mut pixels = self.empty_pixels();
        self.collect(&self.viewport().scale(self.scale).round_out().into());
        self.draw(&mut pixels, &mut Used::default());
        to_rgba(&pixels)
    }

    /// Moves the mouse to a point without pressing it.
    pub fn hover(&mut self, x: f32, y: f32) {
        self.input.hover(Some(Point::new(x, y)));
    }

    /// Presses and releases at a point.
    pub fn click(&mut self, x: f32, y: f32) {
        self.input.pointer_down(Point::new(x, y));
        self.input.pointer_up(Point::new(x, y));
    }

    /// Presses at `from`, moves to `to` and releases.
    pub fn drag(&mut self, from: Point, to: Point) {
        self.input.pointer_down(from);
        self.input.pointer_move(to);
        self.input.pointer_up(to);
    }

    /// Presses and releases a key; see [`KeyEvent`]. Returns whether a view used
    /// it.
    pub fn press(&mut self, key: Key, modifiers: Modifiers) -> bool {
        let text = key.to_text().unwrap_or_default().to_owned();
        let mut event = KeyEvent {
            key,
            text,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let used = batch(|| send_key(&event));
        event.pressed = false;
        event.text.clear();
        batch(|| send_key(&event));
        used
    }

    /// Shows `text` as an input method does while it is being composed.
    pub fn compose(&mut self, text: &str) {
        let shown = Preedit {
            text: text.to_owned(),
            caret: text.len(),
            ..Preedit::default()
        };
        batch(|| compose(Compose::Show(shown)));
    }

    /// Writes `text` as an input method does once it is composed.
    pub fn write(&mut self, text: &str) -> bool {
        batch(|| compose(Compose::Show(Preedit::default())));
        batch(|| send_key(&KeyEvent::composed(text.to_owned())))
    }

    fn take_textures(&mut self) -> usize {
        let glyphs = text::take_upload().map(|upload| (ATLAS, upload));
        let images = self.scene.images.take_pending();
        let mut bytes = 0;
        for (id, upload) in glyphs.into_iter().chain(images) {
            bytes += upload.bytes();
            if !self.buffers.is_empty() {
                self.raster.set_texture(id, &upload);
            }
        }
        for id in self.scene.images.take_freed() {
            self.raster.free_texture(id);
        }
        bytes
    }

    fn collect(&mut self, area: &Region) {
        self.batches.reset();
        for rect in area.rects() {
            let rect = rect.scale(1.0 / self.scale);
            self.batches.clear(rect);
            with_tree(|t| self.scene.draw(t, rect, &mut self.batches));
        }
    }

    fn draw(&mut self, pixels: &mut [u32], used: &mut Used) {
        let mut target = Target::new(pixels, used, self.size, self.scale);
        let background = self.scene.background();
        self.raster.draw(&self.batches, background, &mut target);
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        self.scope.dispose();
    }
}
