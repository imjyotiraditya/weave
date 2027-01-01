//! Views and their properties, and the views without a look of their own:
//! layout, scrolling, text, images, free drawing, and conditional and repeated
//! content. The themed widgets are built from these.

mod canvas;
pub mod component;
mod container;
mod custom;
mod for_each;
mod image;
pub(crate) mod layer;
mod prop;
mod scroll;
pub(crate) mod styled;
mod text;
mod tooltip;
mod when;

pub use canvas::Canvas;
pub use container::{Column, Fragment, Row, Spacer, Stack};
pub use custom::Custom;
pub use for_each::For;
pub use image::Image;
pub use prop::{IntoProp, Prop};
pub use scroll::{List, Scroll};
pub use styled::Styled;
pub use text::Text;
pub use when::Show;

pub(crate) use container::container;
pub(crate) use image::ImageElement;
#[cfg(feature = "accessibility")]
pub(crate) use text::TextElement;

use crate::tree::{NodeId, with_tree};

/// A node in the tree. Every widget and every component is one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a view",
    note = "a component is a view once all its properties without a default are given"
)]
pub trait View: Sized {
    /// The node at the root of the view.
    fn node(self) -> NodeId;
}

impl View for NodeId {
    fn node(self) -> NodeId {
        self
    }
}

impl Styled for NodeId {
    fn change(self, change: impl FnOnce(NodeId) + 'static) -> Self {
        change(self);
        self
    }
}

/// Views that hold children.
#[diagnostic::on_unimplemented(
    message = "`{Self}` takes no children",
    note = "a component takes them if it has a property `children: Children`"
)]
pub trait Container: Sized {
    /// Appends `child`.
    fn child(self, child: impl View) -> Self;

    /// Appends every view in `children`.
    fn children<V: View>(self, children: impl IntoIterator<Item = V>) -> Self {
        children.into_iter().fold(self, Self::child)
    }
}

/// Appends `child` to a node.
pub(crate) fn append(parent: NodeId, child: impl View) {
    let child = child.node();
    with_tree(|t| t.append(parent, child));
}

/// Makes a type with the field `node` a view with the common properties.
macro_rules! node_view {
    ($name:ident $(<$($generic:ident $(: $bound:tt)?),+>)?) => {
        impl$(<$($generic $(: $bound)?),+>)? $crate::views::View for $name$(<$($generic),+>)? {
            fn node(self) -> $crate::tree::NodeId {
                self.node
            }
        }

        impl$(<$($generic $(: $bound)?),+>)? $crate::views::Styled for $name$(<$($generic),+>)? {
            fn change(self, change: impl FnOnce($crate::tree::NodeId) + 'static) -> Self {
                change(self.node);
                self
            }
        }
    };
}

/// Declares a view that is nothing but a handle to one node.
macro_rules! node_widget {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        pub struct $name {
            node: $crate::tree::NodeId,
        }

        $crate::views::node_view!($name);
    };
}

/// Lets a view with the field `node` take children.
macro_rules! node_container {
    ($name:ident) => {
        impl $crate::views::Container for $name {
            fn child(self, child: impl $crate::views::View) -> Self {
                $crate::views::append(self.node, child);
                self
            }
        }
    };
}

/// Declares properties of a view with the field `node` that change the element of
/// that node, in the style of `style_props`.
macro_rules! element_props {
    ($view:ident, $element:ty {$(
        $(#[$doc:meta])*
        $vis:vis $name:ident: $t:ty => $kind:ident, |$e:ident, $v:ident| $apply:expr;
    )*}) => {
        impl $view {$(
            $(#[$doc])*
            $vis fn $name(self, value: impl $crate::views::IntoProp<$t>) -> Self {
                let kind = $crate::tree::Invalidate::$kind;
                $crate::tree::bind_element(self.node, value, kind, |$e: &mut $element, $v: $t| $apply);
                self
            }
        )*}
    };
}

pub(crate) use {element_props, node_container, node_view, node_widget};
