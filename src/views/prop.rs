//! Property values.

use std::fmt;
use std::rc::Rc;

use crate::color::Color;
use crate::geometry::{Corners, Insets, Point};
use crate::reactive::{Signal, effect};
use crate::theme::{TextRole, TextStyle};
use crate::tree::style::{Align, Border, Justify, Layout, Length};

/// A property value: fixed, or computed from signals and kept up to date.
#[derive(Clone)]
pub enum Prop<T> {
    /// Never changes.
    Static(T),
    /// Follows the signals that the closure reads.
    Dynamic(Rc<dyn Fn() -> T>),
}

impl<T: Clone> Prop<T> {
    /// The value now. An effect or property that reads it follows it.
    pub fn get(&self) -> T {
        match self {
            Self::Static(value) => value.clone(),
            Self::Dynamic(read) => read(),
        }
    }
}

/// Shows the value, so that text can contain it: `"{title}"`.
impl<T: fmt::Display> fmt::Display for Prop<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Static(value) => value.fmt(f),
            Self::Dynamic(read) => read().fmt(f),
        }
    }
}

/// Converts plain values, signals and closures into a [`Prop`].
///
/// Passing a closure makes the property reactive: it is re-evaluated, and
/// the node updated, whenever a signal it reads changes.
pub trait IntoProp<T> {
    /// Makes it the value of a property.
    fn into_prop(self) -> Prop<T>;
}

impl<T, F: Fn() -> T + 'static> IntoProp<T> for F {
    fn into_prop(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(self))
    }
}

impl<T> IntoProp<T> for Prop<T> {
    fn into_prop(self) -> Prop<T> {
        self
    }
}

impl<T: Clone + 'static> IntoProp<T> for Signal<T> {
    fn into_prop(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(move || self.get()))
    }
}

macro_rules! static_props {
    ($($t:ty),* $(,)?) => {
        $(impl IntoProp<$t> for $t {
            fn into_prop(self) -> Prop<$t> {
                Prop::Static(self)
            }
        })*
    };
}

static_props!(
    bool,
    f32,
    f64,
    i32,
    i64,
    u8,
    u16,
    u32,
    u64,
    usize,
    Color,
    Length,
    Align,
    Justify,
    Layout,
    Insets,
    Corners,
    Border,
    TextStyle,
    String,
    Point,
    (),
);

impl IntoProp<f32> for i32 {
    fn into_prop(self) -> Prop<f32> {
        Prop::Static(self as f32)
    }
}

impl IntoProp<Length> for f32 {
    fn into_prop(self) -> Prop<Length> {
        Prop::Static(Length::Px(self))
    }
}

impl IntoProp<Length> for i32 {
    fn into_prop(self) -> Prop<Length> {
        Prop::Static(Length::Px(self as f32))
    }
}

impl IntoProp<Insets> for f32 {
    fn into_prop(self) -> Prop<Insets> {
        Prop::Static(Insets::all(self))
    }
}

impl IntoProp<Insets> for i32 {
    fn into_prop(self) -> Prop<Insets> {
        Prop::Static(Insets::all(self as f32))
    }
}

impl IntoProp<Corners> for i32 {
    fn into_prop(self) -> Prop<Corners> {
        Prop::Static(Corners::all(self as f32))
    }
}

impl IntoProp<Corners> for f32 {
    fn into_prop(self) -> Prop<Corners> {
        Prop::Static(Corners::all(self))
    }
}

impl IntoProp<TextStyle> for TextRole {
    fn into_prop(self) -> Prop<TextStyle> {
        Prop::Static(self.into())
    }
}

impl IntoProp<String> for &str {
    fn into_prop(self) -> Prop<String> {
        Prop::Static(self.to_owned())
    }
}

impl IntoProp<Option<Color>> for Color {
    fn into_prop(self) -> Prop<Option<Color>> {
        Prop::Static(Some(self))
    }
}

impl<T: 'static> Prop<T> {
    pub(crate) fn map<U: 'static>(self, f: impl Fn(T) -> U + 'static) -> Prop<U> {
        match self {
            Prop::Static(v) => Prop::Static(f(v)),
            Prop::Dynamic(read) => Prop::Dynamic(Rc::new(move || f(read()))),
        }
    }

    /// Keeps `target` equal to this property. Widgets whose look depends on
    /// several properties hold them in signals and derive colours from those.
    pub(crate) fn forward(self, target: Signal<T>) {
        match self {
            Prop::Static(v) => target.set(v),
            Prop::Dynamic(read) => effect(move || target.set(read())),
        }
    }
}
