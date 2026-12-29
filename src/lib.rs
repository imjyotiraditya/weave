//! Whiplash is a declarative GUI toolkit for Rust.

// The macros name this crate, and it uses them itself.
extern crate self as whiplash;

mod app;
mod color;
mod easing;
mod error;
mod geometry;
mod graphics;
mod reactive;
#[cfg(feature = "testing")]
pub mod testing;
mod text;
mod theme;
mod tree;
mod views;
mod widgets;

pub use app::input::{PointerEvent, PointerPhase};
pub use app::{App, quit, save_frame};
pub use color::{Color, Gradient};
pub use easing::{Easing, damp, lerp, smoothstep};
pub use error::{Error, ErrorKind};
pub use geometry::{Constraints, Corners, Insets, Point, Rect, Size};
pub use graphics::backend::Renderer;
pub use graphics::image::ImageSource;
pub use graphics::mesh::Mesh;
pub use graphics::paint::{Anchor, PaintContext};
pub use reactive::sender::SignalSender;
pub use reactive::ticker::{Ticker, ticker, transition, transition_with};
pub use reactive::timer::{Timer, timer};
pub use reactive::{Scope, Signal, batch, effect, on_cleanup, signal, untrack};
pub use text::{Font, FontWeight, register_font};
pub use theme::{
    ButtonTokens, CardTokens, ChipTokens, ComponentTokens, IconButtonTokens, InteractionTokens,
    Palette, SliderTokens, SwitchTokens, TextRole, TextStyle, Theme, TypeToken, Typography,
    set_theme, theme,
};
pub use tree::NodeId;
pub use tree::element::Element;
pub use tree::style::{Align, Border, Justify, Layout, Length, Style};
#[doc(hidden)]
pub use views::component;
pub use views::component::Children;
pub use views::{
    Canvas, Column, Container, Custom, For, Fragment, Image, IntoProp, List, Prop, Row, Scroll,
    Show, Spacer, Stack, Styled, Text, View,
};
pub use widgets::{
    Button, ButtonKind, Card, Chip, Divider, Icon, IconButton, Segmented, Slider, Switch,
    VerticalDivider,
};
pub use winit::keyboard::{Key, NamedKey};

pub use whiplash_macros::component;

pub use whiplash_macros::view;

/// Everything needed to write views.
pub mod prelude {
    pub use crate::{
        Align, App, Border, Button, ButtonKind, Canvas, Card, Children, Chip, Color, Column,
        Container, Corners, Divider, FontWeight, For, Fragment, Icon, IconButton, Image, Insets,
        IntoProp, Justify, Layout, Length, List, Point, Prop, Row, Scroll, Segmented, Show, Signal,
        SignalSender, Slider, Spacer, Stack, Styled, Switch, Text, TextRole, Theme,
        VerticalDivider, View, component, effect, quit, register_font, set_theme, signal, theme,
        ticker, timer, transition, view,
    };
}

#[cfg(test)]
mod test_layout {
    use crate::geometry::{Rect, Size};
    use crate::theme::Theme;
    use crate::tree::{NodeId, with_tree};

    /// Lays out `root` in a 100x400 viewport and returns the rectangles of
    /// its children, with fragments flattened.
    pub fn flow_rects(root: NodeId) -> Vec<Rect> {
        with_tree(|t| {
            t.root = Some(root);
            crate::tree::layout::layout(t, Size::new(100.0, 400.0), &Theme::default());
            let mut flow = Vec::new();
            t.flow_children(root, false, &mut flow);
            flow.iter().map(|&c| t.nodes[c].rect).collect()
        })
    }
}
