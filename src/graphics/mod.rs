//! From the drawing of each node to the pixels of a frame.
//!
//! `paint` records what a node draws as meshes, boxes and text, `scene` keeps
//! that and finds what changed, `batch` collects what covers the changed area,
//! and a `backend` draws it.

pub mod backend;
pub mod batch;
pub mod image;
pub mod mesh;
pub mod paint;
#[cfg(any(feature = "software", feature = "testing"))]
pub mod raster;
pub mod region;
pub mod scene;
mod shape;
