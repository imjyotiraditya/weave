//! Drawing with OpenGL, OpenGL ES or WebGL.

#[cfg(not(target_family = "wasm"))]
mod egl;
#[cfg(not(target_family = "wasm"))]
mod native;
mod painter;
#[cfg(target_family = "wasm")]
mod web;

#[cfg(not(target_family = "wasm"))]
pub use native::open;
#[cfg(target_family = "wasm")]
pub use web::open;
