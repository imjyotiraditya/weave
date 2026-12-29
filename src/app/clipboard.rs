//! The clipboard of the system.

use std::cell::RefCell;

#[cfg(feature = "clipboard")]
use copypasta::ClipboardProvider;
#[cfg(feature = "clipboard")]
use winit::event_loop::ActiveEventLoop;

/// Holds the text that was copied.
trait Clipboard {
    fn read(&mut self) -> Option<String>;
    fn write(&mut self, text: String);
}

thread_local! {
    static CLIPBOARD: RefCell<Option<Box<dyn Clipboard>>> = const { RefCell::new(None) };
}

/// The text in the clipboard, if it holds any.
pub(crate) fn paste() -> Option<String> {
    CLIPBOARD.with_borrow_mut(|c| c.as_mut()?.read())
}

pub(crate) fn copy(text: &str) {
    CLIPBOARD.with_borrow_mut(|c| {
        if let Some(clipboard) = c
            && !text.is_empty()
        {
            clipboard.write(text.to_owned());
        }
    });
}

#[cfg(feature = "clipboard")]
impl Clipboard for Box<dyn ClipboardProvider> {
    fn read(&mut self) -> Option<String> {
        // An error also means that it holds something other than text.
        self.get_contents().ok()
    }

    fn write(&mut self, text: String) {
        if let Err(e) = self.set_contents(text) {
            log::warn!("cannot copy: {e}");
        }
    }
}

/// Connects to the clipboard of the display. [`disconnect`] must be called
/// before the event loop ends.
#[cfg(feature = "clipboard")]
pub(super) fn connect(event_loop: &ActiveEventLoop) {
    match system_clipboard(event_loop) {
        Ok(clipboard) => CLIPBOARD.set(Some(Box::new(clipboard))),
        Err(e) => log::warn!("there is no clipboard: {e}"),
    }
}

#[cfg(feature = "clipboard")]
type Connection = Result<Box<dyn ClipboardProvider>, Box<dyn std::error::Error + Send + Sync>>;

#[cfg(all(feature = "clipboard", target_os = "linux", feature = "wayland"))]
fn system_clipboard(event_loop: &ActiveEventLoop) -> Connection {
    use copypasta::wayland_clipboard::create_clipboards_from_external;
    use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};

    let RawDisplayHandle::Wayland(handle) = event_loop.display_handle()?.as_raw() else {
        return x11_clipboard();
    };
    // SAFETY: the event loop keeps the connection to the display open, and the
    // clipboard is dropped before the event loop is.
    let (_, clipboard) = unsafe { create_clipboards_from_external(handle.display.as_ptr()) };
    Ok(Box::new(clipboard))
}

#[cfg(all(feature = "clipboard", target_os = "linux", feature = "wayland"))]
fn x11_clipboard() -> Connection {
    #[cfg(feature = "x11")]
    return Ok(Box::new(copypasta::ClipboardContext::new()?));
    #[cfg(not(feature = "x11"))]
    return Err("X11 support is not built in".into());
}

#[cfg(all(
    feature = "clipboard",
    not(all(target_os = "linux", feature = "wayland"))
))]
fn system_clipboard(_: &ActiveEventLoop) -> Connection {
    Ok(Box::new(copypasta::ClipboardContext::new()?))
}

#[cfg(feature = "clipboard")]
pub(super) fn disconnect() {
    CLIPBOARD.set(None);
}

/// Stands in for the system in tests.
#[cfg(feature = "testing")]
pub(crate) fn connect_memory() {
    #[derive(Default)]
    struct Memory(Option<String>);

    impl Clipboard for Memory {
        fn read(&mut self) -> Option<String> {
            self.0.clone()
        }

        fn write(&mut self, text: String) {
            self.0 = Some(text);
        }
    }

    CLIPBOARD.set(Some(Box::new(Memory::default())));
}
