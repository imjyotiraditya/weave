//! Whiplash is a declarative GUI toolkit for Rust.
//!
//! Interfaces are written as a tree of views with named properties:
//!
//! ```no_run
//! use whiplash::prelude::*;
//!
//! fn main() -> Result<(), whiplash::Error> {
//!     App::new("Thermostat").size(480.0, 320.0).run(|| {
//!         let target = signal(0.5_f32);
//!         let heating = signal(true);
//!         view! {
//!             Column(padding: 24, gap: 16) {
//!                 Text("{16.0 + target.get() * 12.0:.0} °C", style: TextRole::Display)
//!                 Slider(target)
//!                 Row(gap: 12, align: Align::Center) {
//!                     Text("Heating", weight: 1)
//!                     Switch(heating)
//!                 }
//!             }
//!         }
//!     })
//! }
//! ```
//!
//! # Writing views
//!
//! [`view!`] writes a tree: the properties of a view in parentheses, by name,
//! and its children in braces. [`component`](macro@component) makes a function a
//! view with properties of its own. Both describe their syntax in full.
//!
//! ```
//! use whiplash::prelude::*;
//!
//! #[component]
//! fn Heating(on: Signal<bool>) -> impl View {
//!     view! {
//!         Row(gap: 12, align: Align::Center) {
//!             Text("Heating", style: TextRole::Title, weight: 1)
//!             Switch(on)
//!         }
//!     }
//! }
//! ```
//!
//! The properties all views share are the methods of [`Styled`], and those of
//! one widget are the methods on its own page.
//!
//! # State
//!
//! What can change is in a [`Signal`], a small handle that is copied into
//! closures. Text and properties that read it follow it, and so does an
//! [`effect`]:
//!
//! ```
//! use whiplash::prelude::*;
//!
//! let celsius = signal(20.0_f32);
//! let shown = signal(String::new());
//! effect(move || shown.set(format!("{:.0} °F", celsius.get() * 1.8 + 32.0)));
//! celsius.set(25.0);
//! assert_eq!(shown.get(), "77 °F");
//! ```
//!
//! Signals belong to the thread of the interface. Other threads write to one
//! through its [`sender`](Signal::sender), at any rate: only the last value before
//! a frame counts.
//!
//! [`timer`] runs something later, [`ticker`] in every frame while something
//! moves, and [`transition`] makes a value follow another smoothly.
//!
//! # Look
//!
//! Whiplash bundles no fonts: register those of the interface with
//! [`register_font`] first, or text is left out. Colours, type and the metrics
//! of the widgets come from the [`Theme`], which [`set_theme`] replaces at any
//! time.
//!
//! ```
//! use whiplash::prelude::*;
//!
//! let mut theme = Theme::default().font_family("Inter");
//! theme.colors.accent = Color::hex(0x00796b);
//! theme.components.button.radius = 22.0;
//! set_theme(theme);
//! ```
//!
//! To draw freely use a [`Canvas`], and for a node with its own size
//! implement [`Element`]:
//!
//! ```
//! use whiplash::PaintContext;
//! use whiplash::prelude::*;
//!
//! fn level(share: Signal<f32>) -> impl View {
//!     let draw = |cx: &mut PaintContext<'_>, share: &f32| {
//!         let (mut area, color) = (cx.bounds(), cx.theme().colors.accent);
//!         area.size.width *= share;
//!         cx.fill_rect(area, 4.0, color);
//!     };
//!     view! { Canvas(share, draw, height: 8) }
//! }
//! ```
//!
//! # How updates work
//!
//! The tree is built once. A property given a closure re-evaluates it only
//! when a [`Signal`] it read changes, and updates only its own node. A
//! changed node invalidates either its paint or its layout; the next frame
//! re-measures and redraws just the invalidated nodes, and repaints just the
//! pixels that differ. While nothing changes there are no frames at all.
//!
//! # Platforms and features
//!
//! Whiplash runs on Windows, on Linux with Wayland or X11, and in the browser
//! with the `software` renderer. A [`Renderer`] draws the window, with OpenGL or
//! without a GPU.
//!
//! | Feature | Adds |
//! |---|---|
//! | `opengl` | Drawing with OpenGL 2.1, OpenGL ES 2.0 or later |
//! | `software` | Drawing without a GPU; off by default |
//! | `wayland`, `x11` | The window systems to support on Linux |
//! | `window-frame` | A title bar where a Wayland compositor draws none |
//! | `clipboard` | Copying and pasting between applications |
//! | `accessibility` | Support for screen readers; off by default |
//! | `jpeg`, `svg`, `webp` | Image formats besides PNG |
//! | `testing` | The module `testing`; off by default |
//!
//! A device usually needs one renderer and one window system:
//!
//! ```toml
//! whiplash = { version = "0.1", default-features = false, features = ["software", "wayland"] }
//! ```
//!
//! # Testing
//!
//! `testing::TestWindow` runs a view in memory. It takes clicks and keys, gives
//! back the pixels, and counts what each frame costs.

#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(missing_docs)]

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
pub use app::keyboard::KeyEvent;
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
    Palette, SliderTokens, SwitchTokens, TextInputTokens, TextRole, TextStyle, Theme, TypeToken,
    Typography, set_theme, theme,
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
    Button, ButtonKind, Card, Checkbox, Chip, Dialog, Divider, Icon, IconButton, Menu, MenuItem,
    Progress, Segmented, Select, Slider, Switch, TextInput, VerticalDivider,
};
pub use winit::keyboard::{Key, ModifiersState as Modifiers, NamedKey};

/// Makes a function a component: a view with properties of its own.
///
/// ```
/// use whiplash::prelude::*;
///
/// /// A heading with something below it.
/// #[component]
/// fn Section(
///     /// Shown above the content.
///     title: Prop<String>,
///     #[default(16)] spacing: f32,
///     children: Children,
/// ) -> impl View {
///     view! {
///         Column(gap: spacing) {
///             Text(title, style: TextRole::Title)
///             (children)
///         }
///     }
/// }
///
/// let trips = signal(12);
/// view! {
///     Section(title: "{trips} trips", padding: 24) {
///         Text("Since March")
///     }
/// };
/// ```
///
/// The function is an ordinary one that runs once for each use. Its parameters
/// are the properties:
///
/// - A property has to be given, or the component is not a view and does not
///   compile. One with `#[default(value)]` may be left out.
/// - `Prop<T>` takes a value, a signal or a closure, as the properties of the
///   widgets do. Pass it on, or read it with [`Prop::get`] where that is
///   followed, such as in a closure.
/// - Any other type takes a value of that type. A `String` also takes `&str`,
///   and an `f32` a whole number.
/// - `impl Trait` works as usual, for example `on_done: impl Fn() + 'static`.
/// - `children: Children` takes the views in braces. `(children)` places them.
///
/// Every component also has the properties that all views share, the methods of
/// [`Styled`]. They apply to the view that the function returns.
pub use whiplash_macros::component;

/// Writes a tree of views.
///
/// ```
/// use whiplash::prelude::*;
///
/// fn volume_panel(volume: Signal<f32>, outputs: Signal<Vec<String>>) -> impl View {
///     view! {
///         Column(gap: 16, padding: 24) {
///             Text("Volume {volume.get() * 100.0:.0} %", style: TextRole::Title)
///             Slider(volume)
///             if volume.get() == 0.0 {
///                 Text("Muted", color: Color::hex(0xb3261e))
///             }
///             for name in outputs.get() {
///                 Text("{name}")
///             }
///             Button("Reset", on_click: move || volume.set(0.5))
///         }
///     }
/// }
/// ```
///
/// # Syntax
///
/// ```text
/// views     = view*
/// view      = element | if | for | match | let | "(" expression ")"
/// element   = path [ "(" arguments ")" ] [ "{" views "}" ]    one of the two at least
/// arguments = value, ... name ":" value, ...                  separated by commas
/// value     = expression | text
/// if        = "if" condition "{" views "}" [ "else" ( if | "{" views "}" ) ]
/// for       = "for" pattern "in" expression "{" views "}"
/// match     = "match" expression "{" arm* "}"
/// arm       = pattern [ "if" expression ] "=>" ( view | "{" views "}" ) [ "," ]
/// ```
///
/// **Elements.** `Name(value, property: value) { children }` is a widget or a
/// [`macro@component`]. Values without a name come first; they are what the `new`
/// function of a widget takes, such as the label of a button. A property is a
/// method with one value: those of the widget, and those of [`Styled`], which
/// all views share.
///
/// **Values.** A property takes a value, a [`Signal`] or a closure. The last two
/// keep it up to date: `enabled: move || count.get() > 0`.
///
/// **Text.** A string literal can contain values in braces, each with a format
/// as in [`format!`]: `"{speed} km/h"`, `"{level.get() * 100.0:.0} %"`. The text
/// follows the signals in it. Values given by name alone are cloned. `{{` and
/// `}}` are braces.
///
/// **Conditions.** `if` and `else` show one of two groups of views and change
/// between them when the condition does. `if let` and `match` build their views
/// again whenever a signal read by their expression changes. A group that is
/// not shown does not exist, and neither does its state.
///
/// **Repetition.** `for` builds its views for each item, and all of them again
/// when a signal read by the expression changes. For many rows use a [`List`].
///
/// **Anything else.** `(expression)` places any [`View`], and `let` names a value
/// for the views after it.
///
/// Several views without a parent make a [`Fragment`].
pub use whiplash_macros::view;

/// Everything needed to write views.
pub mod prelude {
    pub use crate::{
        Align, App, Border, Button, ButtonKind, Canvas, Card, Checkbox, Children, Chip, Color,
        Column, Container, Corners, Dialog, Divider, FontWeight, For, Fragment, Icon, IconButton,
        Image, Insets, IntoProp, Justify, Layout, Length, List, Menu, MenuItem, Point, Progress,
        Prop, Row, Scroll, Segmented, Select, Show, Signal, SignalSender, Slider, Spacer, Stack,
        Styled, Switch, Text, TextInput, TextRole, Theme, VerticalDivider, View, component, effect,
        quit, register_font, set_theme, signal, theme, ticker, timer, transition, view,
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
