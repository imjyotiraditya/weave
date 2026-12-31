//! Input methods of Wayland compositors that offer only version 1 of the text
//! input protocol, such as Weston and its keyboard on the screen. winit speaks
//! version 3.

use std::cell::Cell;
use std::error::Error;
use std::io;
use std::rc::Rc;
use std::thread::{self, JoinHandle};

use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_keyboard::KeyState;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::text_input::zv1::client::zwp_text_input_manager_v1::ZwpTextInputManagerV1;
use wayland_protocols::wp::text_input::zv1::client::zwp_text_input_v1::{
    self, ContentHint, ContentPurpose, ZwpTextInputV1,
};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::raw_window_handle::{
    HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
};
use winit::window::Window;

use crate::app::keyboard::{Compose, KeyEvent, Preedit, TypingArea, compose, send_key};
use crate::reactive::sender::run_on_ui;
use crate::tree::with_tree;

type Problem = Box<dyn Error + Send + Sync>;

thread_local! {
    /// Whether the input method is composing a text.
    static COMPOSING: Cell<bool> = const { Cell::new(false) };
    /// Whether it serves this window.
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// Whether a key of it is down, of those that are sent as keys.
    static KEY_DOWN: Cell<bool> = const { Cell::new(false) };
    /// The byte of the text that what it was told starts at.
    static TOLD_FROM: Cell<usize> = const { Cell::new(0) };
}

/// Where the events for the text input are read.
enum Events {
    Waiting(EventQueue<Reader>),
    /// By a thread, which runs only while text is typed. winit wakes the
    /// application for no events but its own.
    Read(JoinHandle<EventQueue<Reader>>),
}

/// The text input of a window.
pub struct TextInput {
    connection: Connection,
    queue: QueueHandle<Reader>,
    events: Option<Events>,
    seat: WlSeat,
    surface: WlSurface,
    text_input: ZwpTextInputV1,
    /// Counts what the input method was told.
    serial: u32,
    typing: bool,
    told: Option<TypingArea>,
    /// Keeps the connection open, so it is dropped last.
    _window: Rc<Window>,
}

impl TextInput {
    /// Returns `None` if winit works with the input method, or there is none.
    pub fn connect(window: &Rc<Window>) -> Option<Self> {
        let text_input = Self::try_connect(window);
        text_input.unwrap_or_else(|e| {
            log::warn!("cannot reach the input method: {e}");
            None
        })
    }

    fn try_connect(window: &Rc<Window>) -> Result<Option<Self>, Problem> {
        let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(surface)) = (
            window.display_handle()?.as_raw(),
            window.window_handle()?.as_raw(),
        ) else {
            return Ok(None);
        };
        // SAFETY: the window keeps the display open, and outlives the backend
        // and the thread that reads from it.
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, events) = registry_queue_init::<Reader>(&connection)?;
        let newer = globals.contents().with_list(|list| {
            let mut names = list.iter().map(|global| &*global.interface);
            names.any(|name| name == "zwp_text_input_manager_v3")
        });
        let queue = events.handle();
        let manager = globals.bind::<ZwpTextInputManagerV1, _, _>(&queue, 1..=1, ());
        let (false, Ok(manager)) = (newer, manager) else {
            return Ok(None);
        };
        // SAFETY: the surface is that of the window, which outlives its use.
        let surface =
            unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast())? };
        Ok(Some(Self {
            seat: globals.bind(&queue, 1..=1, ())?,
            surface: WlSurface::from_id(&connection, surface)?,
            text_input: manager.create_text_input(&queue, ()),
            events: Some(Events::Waiting(events)),
            queue,
            connection,
            serial: 0,
            typing: false,
            told: None,
            _window: window.clone(),
        }))
    }

    /// Tells where text is typed, if any is. `scale` leads to the pixels of the
    /// surface.
    pub fn type_at(&mut self, area: Option<&TypingArea>, scale: f32) {
        match area {
            Some(area) if self.told.as_ref() == Some(area) => return,
            Some(area) => match self.start() {
                Ok(()) => self.describe(area, scale),
                Err(e) => log::warn!("cannot read from the input method: {e}"),
            },
            // Weston's keyboard crashes if it is let go of while a key is down.
            None if !self.typing || KEY_DOWN.get() => return,
            None => self.stop(),
        }
        self.told = area.cloned();
        // An error shows when winit reads.
        let _ = self.connection.flush();
    }

    /// Tells it again, and returns to an input method that left for another
    /// window.
    pub fn forget(&mut self) {
        self.told = None;
    }

    fn start(&mut self) -> io::Result<()> {
        if self.typing && ACTIVE.get() {
            return Ok(());
        }
        if !self.typing {
            let events = match self.events.take() {
                Some(Events::Read(thread)) => thread.join().ok(),
                Some(Events::Waiting(events)) => Some(events),
                None => None,
            };
            let Some(events) = events else {
                return Err(io::ErrorKind::BrokenPipe.into());
            };
            let thread = thread::Builder::new().name("ruthless-text-input".into());
            self.events = Some(Events::Read(thread.spawn(move || read(events))?));
            self.typing = true;
        }
        ACTIVE.set(true);
        self.text_input.activate(&self.seat, &self.surface);
        self.text_input.show_input_panel();
        Ok(())
    }

    fn describe(&mut self, area: &TypingArea, scale: f32) {
        if COMPOSING.get() && !area.composing {
            COMPOSING.set(false);
            self.text_input.reset();
        }
        let (hint, purpose) = if area.secret {
            (ContentHint::Password, ContentPurpose::Password)
        } else {
            (ContentHint::Default, ContentPurpose::Normal)
        };
        self.text_input.set_content_type(hint, purpose);
        // Only what is before the caret, so that it is clear what an index means;
        // see `place`.
        let end = area.before.len() as u32;
        self.text_input
            .set_surrounding_text(area.before.clone(), end, end);
        TOLD_FROM.set(area.before_start);
        let caret = area.caret.scale(scale);
        self.text_input.set_cursor_rectangle(
            caret.x() as i32,
            caret.y() as i32,
            caret.width().ceil() as i32,
            caret.height() as i32,
        );
        self.serial = self.serial.wrapping_add(1);
        self.text_input.commit_state(self.serial);
    }

    fn stop(&mut self) {
        self.typing = false;
        COMPOSING.set(false);
        self.text_input.hide_input_panel();
        self.text_input.deactivate(&self.seat);
        // The answer ends the thread.
        self.connection.display().sync(&self.queue, ());
    }
}

impl Drop for TextInput {
    fn drop(&mut self) {
        KEY_DOWN.set(false);
        self.type_at(None, 1.0);
        if let Some(Events::Read(thread)) = self.events.take() {
            // It has nothing to tell anymore, even if it panicked.
            let _ = thread.join();
        }
    }
}

/// Passes the events on until the answer that [`TextInput::stop`] asks for.
fn read(mut events: EventQueue<Reader>) -> EventQueue<Reader> {
    let mut reader = Reader::default();
    while !reader.stopped {
        // It fails when the display is gone, which ends the application.
        if events.blocking_dispatch(&mut reader).is_err() {
            break;
        }
    }
    events
}

/// Collects the events that belong together.
#[derive(Default)]
struct Reader {
    /// The caret in the text that comes next; negative if it is not to show.
    preedit_caret: Option<i32>,
    /// What the next text replaces: an index and a number of bytes.
    delete: Option<(i32, u32)>,
    stopped: bool,
}

impl Dispatch<ZwpTextInputV1, ()> for Reader {
    fn event(
        reader: &mut Self,
        _: &ZwpTextInputV1,
        event: zwp_text_input_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_text_input_v1::Event;

        match event {
            Event::PreeditCursor { index } => reader.preedit_caret = Some(index),
            Event::PreeditString { text, commit, .. } => {
                let caret = reader.preedit_caret.take();
                let caret = caret.and_then(|at| usize::try_from(at).ok());
                let caret = caret.map_or(text.len(), |at| text.floor_char_boundary(at));
                run_on_ui(move || {
                    COMPOSING.set(!text.is_empty());
                    compose(Compose::Show(Preedit {
                        text,
                        caret,
                        fallback: commit,
                    }));
                });
            }
            Event::DeleteSurroundingText { index, length } => reader.delete = Some((index, length)),
            Event::CommitString { text, .. } => {
                let delete = reader.delete.take();
                run_on_ui(move || {
                    COMPOSING.set(false);
                    compose(Compose::Show(Preedit::default()));
                    if let Some((index, bytes)) = delete {
                        compose(Compose::Delete {
                            index: place(index),
                            bytes: bytes as usize,
                        });
                    }
                    send_key(&KeyEvent::composed(text));
                });
            }
            Event::Keysym { sym, state, .. } => {
                let pressed = state == KeyState::Pressed as u32;
                if let Some(key) = named_key(sym) {
                    run_on_ui(move || {
                        KEY_DOWN.set(pressed);
                        // Typing may have to end now.
                        with_tree(|t| t.frame_requested |= !pressed);
                        send_key(&KeyEvent {
                            key: Key::Named(key),
                            text: String::new(),
                            pressed,
                            repeat: false,
                            modifiers: ModifiersState::empty(),
                        });
                    });
                }
            }
            Event::Leave => run_on_ui(|| {
                ACTIVE.set(false);
                KEY_DOWN.set(false);
            }),
            _ => {}
        }
    }
}

/// Where text is deleted, as in [`Compose::Delete`].
///
/// The protocol counts from the caret. The keyboard of Weston counts from the
/// start of the text it was told instead, which is never negative, while text
/// before the caret always is by the protocol.
fn place(index: i32) -> isize {
    let index = index as isize;
    if index < 0 {
        index
    } else {
        index.saturating_add_unsigned(TOLD_FROM.get())
    }
}

/// The keys that are sent as such, by their numbers in X11.
fn named_key(sym: u32) -> Option<NamedKey> {
    Some(match sym {
        0xff08 => NamedKey::Backspace,
        0xff09 => NamedKey::Tab,
        0xff0d | 0xff8d => NamedKey::Enter,
        0xff1b => NamedKey::Escape,
        0xff50 => NamedKey::Home,
        0xff51 => NamedKey::ArrowLeft,
        0xff52 => NamedKey::ArrowUp,
        0xff53 => NamedKey::ArrowRight,
        0xff54 => NamedKey::ArrowDown,
        0xff55 => NamedKey::PageUp,
        0xff56 => NamedKey::PageDown,
        0xff57 => NamedKey::End,
        0xffff => NamedKey::Delete,
        _ => return None,
    })
}

impl Dispatch<WlCallback, ()> for Reader {
    fn event(
        reader: &mut Self,
        _: &WlCallback,
        _: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        reader.stopped = true;
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Reader {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Reader: ignore WlSeat);
delegate_noop!(Reader: ZwpTextInputManagerV1);
