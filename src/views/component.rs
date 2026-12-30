//! What the code made by [`component`](macro@crate::component) uses.

use super::Fragment;
use crate::tree::NodeId;

/// The views in braces after a component, as the type of its property
/// `children`. Place them with `(children)`.
pub type Children = Fragment;

/// In place of a property that was not given yet.
#[derive(Debug)]
pub struct Missing;

/// A property that was given.
#[derive(Debug)]
pub struct Given<T>(pub T);

/// Common properties given to a component before it has a node.
#[derive(Default)]
pub struct Changes(Vec<Box<dyn FnOnce(NodeId)>>);

impl Changes {
    /// Keeps a change until there is a node.
    pub fn push(&mut self, change: impl FnOnce(NodeId) + 'static) {
        self.0.push(Box::new(change));
    }

    /// Makes the changes to `node` and returns it.
    pub fn apply(self, node: NodeId) -> NodeId {
        self.0.into_iter().for_each(|change| change(node));
        node
    }
}

/// What a property that is not a [`Prop`](crate::Prop) can be given as: its
/// own type, text for a `String` and a whole number for an `f32`.
pub trait IntoValue<T> {
    /// The value of the property.
    fn into_value(self) -> T;
}

impl<T> IntoValue<T> for T {
    fn into_value(self) -> T {
        self
    }
}

impl IntoValue<String> for &str {
    fn into_value(self) -> String {
        self.to_owned()
    }
}

impl IntoValue<f32> for i32 {
    fn into_value(self) -> f32 {
        self as f32
    }
}
