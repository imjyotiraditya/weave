//! The properties that all views share.

use std::rc::Rc;

use super::IntoProp;
use super::tooltip::add_tooltip;
use crate::app::input::PointerEvent;
use crate::app::keyboard::KeyEvent;
use crate::color::Color;
use crate::geometry::{Corners, Insets, Point};
use crate::reactive::{Signal, effect};
use crate::tree::style::{Align, Border, Justify, Layout, Length};
use crate::tree::{Invalidate, NodeId, assign, bind, describe, with_tree};

/// Runs `f` whenever the node gets the focus or loses it.
pub(crate) fn on_focus(node: NodeId, f: impl Fn(bool) + 'static) {
    with_tree(|t| {
        let slot = &mut t.nodes[node].on_focus;
        *slot = Some(match slot.take() {
            Some(first) => Rc::new(move |now| {
                first(now);
                f(now);
            }),
            None => Rc::new(f),
        });
    });
}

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
/// Each takes a plain value, a [`Signal`] or a closure; see [`IntoProp`].
pub trait Styled: Sized {
    /// Runs `change` on the node, for a component once it is built.
    #[doc(hidden)]
    fn change(self, change: impl FnOnce(NodeId) + 'static) -> Self;

    style_props! {
        /// How the children are arranged.
        layout: Layout => Layout, |s, v| assign(&mut s.layout, v);
        /// Width; without it as wide as the content.
        width: Length => Layout, |s, v| assign(&mut s.width, v);
        /// Height; without it as high as the content.
        height: Length => Layout, |s, v| assign(&mut s.height, v);
        /// The least width, whatever `width` says.
        min_width: f32 => Layout, |s, v| assign(&mut s.min_width, v);
        /// The least height, whatever `height` says.
        min_height: f32 => Layout, |s, v| assign(&mut s.min_height, v);
        /// The most width, whatever `width` says.
        max_width: f32 => Layout, |s, v| assign(&mut s.max_width, v);
        /// The most height, whatever `height` says.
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
        /// Padding above the content.
        padding_top: f32 => Layout, |s, v| assign(&mut s.padding.top, v);
        /// Padding below the content.
        padding_bottom: f32 => Layout, |s, v| assign(&mut s.padding.bottom, v);
        /// Padding on the side where text starts.
        padding_start: f32 => Layout, |s, v| assign(&mut s.padding.left, v);
        /// Padding on the side where text ends.
        padding_end: f32 => Layout, |s, v| assign(&mut s.padding.right, v);
        /// Space between children.
        gap: f32 => Layout, |s, v| assign(&mut s.gap, v);
        /// Share of the parent's free space; see [`Style::weight`](crate::Style::weight).
        weight: f32 => Layout, |s, v| assign(&mut s.weight, v);
        /// What happens to free space along the layout axis.
        justify: Justify => Layout, |s, v| assign(&mut s.justify, v);
        /// Where the children are across the layout axis.
        align: Align => Layout, |s, v| assign(&mut s.align, v);
        /// Where this view is across the axis of its parent, in place of what the parent says.
        align_self: Align => Layout, |s, v| assign(&mut s.align_self, Some(v));
        /// Places the view at this offset from the start of the parent's content
        /// box, outside the parent's flow.
        offset: Point => Layout, |s, v| assign(&mut s.offset, Some(v));
        /// Whether the children are cut off at the edges of the view.
        clip: bool => Clip, |s, v| assign(&mut s.clip, v);
        /// Colour behind the content.
        background: Color => Paint, |s, v| assign(&mut s.background, v);
        /// A border inside the bounds.
        border: Border => Paint, |s, v| assign(&mut s.border, Some(v));
        /// Corner radius of the background, border and clip.
        corners: Corners => Paint, |s, v| assign(&mut s.corners, v);
        /// Corner radius at the top, where text starts.
        top_start: f32 => Paint, |s, v| assign(&mut s.corners.top_start, v);
        /// Corner radius at the top, where text ends.
        top_end: f32 => Paint, |s, v| assign(&mut s.corners.top_end, v);
        /// Corner radius at the bottom, where text starts.
        bottom_start: f32 => Paint, |s, v| assign(&mut s.corners.bottom_start, v);
        /// Corner radius at the bottom, where text ends.
        bottom_end: f32 => Paint, |s, v| assign(&mut s.corners.bottom_end, v);
        /// Moves the view and its children on screen, without a new layout.
        translate: Point => Placement, |s, v| assign(&mut s.translate, v);
        /// Fades the view and its children.
        opacity: f32 => Placement, |s, v| assign(&mut s.opacity, v.clamp(0.0, 1.0));
        /// Whether the view and its children take input. If not they are faded.
        enabled: bool => Placement, |s, v| assign(&mut s.enabled, v);
        /// Raises the view above its surroundings with a shadow.
        elevation: f32 => Layout, |s, v| assign(&mut s.elevation, v.max(0.0));
        /// Colour of the hover and press overlay; see [`Style::highlight`](crate::Style::highlight).
        highlight: Color => Paint, |s, v| assign(&mut s.highlight, Some(v));
    }

    /// The same width and height.
    fn size(self, value: impl IntoProp<Length> + Clone) -> Self {
        self.width(value.clone()).height(value)
    }

    /// What a screen reader says for the view. Views with a text of their own,
    /// such as buttons, need none, but icons, switches, sliders and drawings do.
    /// Used with the feature `accessibility`.
    fn description(self, text: impl IntoProp<String>) -> Self {
        let text = text.into_prop();
        self.change(move |node| describe(node, text))
    }

    /// Shows a short text beside the view while the mouse rests on it. A touch
    /// screen never shows it, so the view must make sense without.
    fn tooltip(self, text: impl IntoProp<String>) -> Self {
        let text = text.into_prop();
        self.change(move |node| add_tooltip(node, text))
    }

    /// Runs `f` when the view is tapped.
    fn on_click(self, f: impl Fn() + 'static) -> Self {
        let f = Rc::new(f);
        self.change(|node| with_tree(|t| t.nodes[node].on_click = Some(f)))
    }

    /// Gives the view the keyboard while `focused` is true; the signal follows
    /// when the focus moves. One view has it at a time. Tab moves it through the
    /// views that can be clicked and those with this property.
    fn focus(self, focused: Signal<bool>) -> Self {
        self.change(move |node| {
            with_tree(|t| t.nodes[node].focusable = true);
            on_focus(node, move |now| focused.set_if_changed(now));
            effect(move || {
                let wanted = focused.get();
                with_tree(|t| t.request_focus(node, wanted));
            });
        })
    }

    /// Runs `f` for each key that goes down or up while the view or one inside
    /// it has the focus. `f` returns whether it used the key; if not, the view
    /// around this one receives it.
    fn on_key(self, f: impl Fn(&KeyEvent) -> bool + 'static) -> Self {
        let f = Rc::new(f);
        self.change(|node| with_tree(|t| t.nodes[node].on_key = Some(f)))
    }

    /// Receives every pointer event on the view, for gestures such as dragging.
    fn on_pointer(self, f: impl Fn(PointerEvent) + 'static) -> Self {
        let f = Rc::new(f);
        self.change(|node| with_tree(|t| t.nodes[node].on_pointer = Some(f)))
    }
}
