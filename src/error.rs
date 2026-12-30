//! What can fail.

use std::fmt;

type Source = Box<dyn std::error::Error + 'static>;

/// What failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Reading a font.
    Font,
    /// The connection to the window system.
    EventLoop,
    /// Creating the window.
    Window,
    /// Drawing to the window.
    Renderer,
}

/// An error that ended an [`App`](crate::App) or kept it from starting, or a
/// font that cannot be read.
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    source: Source,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, source: impl Into<Source>) -> Self {
        Self {
            kind,
            source: source.into(),
        }
    }

    /// What went wrong, to act on it.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            ErrorKind::Font => "the font cannot be read",
            ErrorKind::EventLoop => "the window system failed",
            ErrorKind::Window => "the window cannot be created",
            ErrorKind::Renderer => "the window cannot be drawn",
        })?;
        write!(f, ": {}", self.source)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.source)
    }
}
