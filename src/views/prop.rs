//! Property values.

use std::fmt;
use std::rc::Rc;

use crate::color::Color;
use crate::geometry::{Corners, Insets, Point};
use crate::reactive::{Signal, effect};
use crate::theme::{TextRole, TextStyle};
use crate::tree::Kind;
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

/// Lets values be given for properties of their own type, or of another one that
/// they are converted to.
macro_rules! static_props {
    ($($from:ty),* $(,)?) => {
        static_props!($($from => $from, |v| v;)*);
    };
    ($($from:ty => $t:ty, |$v:ident| $value:expr;)*) => {
        $(impl IntoProp<$t> for $from {
            fn into_prop(self) -> Prop<$t> {
                let $v = self;
                Prop::Static($value)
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

static_props! {
    i32 => f32, |v| v as f32;
    f32 => Length, |v| Length::Px(v);
    i32 => Length, |v| Length::Px(v as f32);
    f32 => Insets, |v| Insets::all(v);
    i32 => Insets, |v| Insets::all(v as f32);
    f32 => Corners, |v| Corners::all(v);
    i32 => Corners, |v| Corners::all(v as f32);
    TextRole => TextStyle, |v| v.into();
    &str => String, |v| v.to_owned();
    Color => Option<Color>, |v| Some(v);
    Kind => Option<Kind>, |v| Some(v);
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
