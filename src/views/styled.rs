//! The properties that all views share.

use std::rc::Rc;

use super::IntoProp;
use crate::app::input::PointerEvent;
use crate::color::Color;
use crate::geometry::{Corners, Insets, Point};
use crate::tree::style::{Align, Border, Justify, Layout, Length};
use crate::tree::{Invalidate, NodeId, assign, bind, with_tree};

macro_rules! style_props {
    ($(
        $(#[$doc:meta])*
        $name:ident: $t:ty => $kind:ident, |$s:ident, $v:ident| $apply:expr;
    )*) => {
        $(
            $(#[$doc])*
            fn $name(self, value: impl IntoProp<$t>) -> Self {
                let value = value.into_prop();
                self.change(move |node| bind(node, value, Invalidate::$kind, |node, $v: $t| {
                    let $s = &mut node.style;
                    $apply
                }))
            }
        )*
    };
}

/// Layout, decoration and input modifiers shared by every view.
///
/// Each takes a plain value, a [`Signal`](crate::Signal) or a closure; see [`IntoProp`].
pub trait Styled: Sized {
    /// Runs `change` on the node, for a component once it is built.
    #[doc(hidden)]
    fn change(self, change: impl FnOnce(NodeId) + 'static) -> Self;

    style_props! {
        /// How the children are arranged.
        layout: Layout => Layout, |s, v| assign(&mut s.layout, v);
        width: Length => Layout, |s, v| assign(&mut s.width, v);
        height: Length => Layout, |s, v| assign(&mut s.height, v);
        min_width: f32 => Layout, |s, v| assign(&mut s.min_width, v);
        min_height: f32 => Layout, |s, v| assign(&mut s.min_height, v);
        max_width: f32 => Layout, |s, v| assign(&mut s.max_width, v);
        max_height: f32 => Layout, |s, v| assign(&mut s.max_height, v);
        /// Padding on all four sides.
        padding: Insets => Layout, |s, v| assign(&mut s.padding, v);
        /// Left and right padding.
        padding_horizontal: f32 => Layout, |s, v| {
            let padding = Insets { left: v, right: v, ..s.padding };
            assign(&mut s.padding, padding)
        };
        /// Top and bottom padding.
        padding_vertical: f32 => Layout, |s, v| {
            let padding = Insets { top: v, bottom: v, ..s.padding };
            assign(&mut s.padding, padding)
        };
        padding_top: f32 => Layout, |s, v| assign(&mut s.padding.top, v);
        padding_bottom: f32 => Layout, |s, v| assign(&mut s.padding.bottom, v);
        padding_start: f32 => Layout, |s, v| assign(&mut s.padding.left, v);
        padding_end: f32 => Layout, |s, v| assign(&mut s.padding.right, v);
        /// Space between children.
        gap: f32 => Layout, |s, v| assign(&mut s.gap, v);
        /// Share of the parent's free space; see [`Style::weight`](crate::Style::weight).
        weight: f32 => Layout, |s, v| assign(&mut s.weight, v);
        justify: Justify => Layout, |s, v| assign(&mut s.justify, v);
        align: Align => Layout, |s, v| assign(&mut s.align, v);
        align_self: Align => Layout, |s, v| assign(&mut s.align_self, Some(v));
        /// Places the view at this offset from the parent's content box,
        /// outside the parent's flow.
        offset: Point => Layout, |s, v| assign(&mut s.offset, Some(v));
        clip: bool => Paint, |s, v| assign(&mut s.clip, v);
        background: Color => Paint, |s, v| assign(&mut s.background, v);
        /// A border inside the bounds.
        border: Border => Paint, |s, v| assign(&mut s.border, Some(v));
        /// Corner radius of the background, border and clip.
        corners: Corners => Paint, |s, v| assign(&mut s.corners, v);
        top_start: f32 => Paint, |s, v| assign(&mut s.corners.top_start, v);
        top_end: f32 => Paint, |s, v| assign(&mut s.corners.top_end, v);
        bottom_start: f32 => Paint, |s, v| assign(&mut s.corners.bottom_start, v);
        bottom_end: f32 => Paint, |s, v| assign(&mut s.corners.bottom_end, v);
        /// Moves the view and its children on screen, without a new layout.
        translate: Point => Placement, |s, v| assign(&mut s.translate, v);
        /// Fades the view and its children.
        opacity: f32 => Placement, |s, v| assign(&mut s.opacity, v.clamp(0.0, 1.0));
        /// Raises the view above its surroundings with a shadow.
        elevation: f32 => Layout, |s, v| assign(&mut s.elevation, v.max(0.0));
        /// Colour of the hover and press overlay; see [`Style::highlight`](crate::Style::highlight).
        highlight: Color => Paint, |s, v| assign(&mut s.highlight, Some(v));
    }

    /// The same width and height.
    fn size(self, value: impl IntoProp<Length> + Clone) -> Self {
        self.width(value.clone()).height(value)
    }

    /// Runs `f` when the view is tapped.
    fn on_click(self, f: impl Fn() + 'static) -> Self {
        let f = Rc::new(f);
        self.change(|node| with_tree(|t| t.nodes[node].on_click = Some(f)))
    }

    /// Receives every pointer event on the view, for gestures such as dragging.
    fn on_pointer(self, f: impl Fn(PointerEvent) + 'static) -> Self {
        let f = Rc::new(f);
        self.change(|node| with_tree(|t| t.nodes[node].on_pointer = Some(f)))
    }
}
