//! Ruthless's design system: colours, type scale and per-widget metrics.
//!
//! The system is deliberately small. An interface is mostly neutral: a warm
//! near-black ink on light grounds (or the reverse), hairlines drawn in a
//! faint tint of that ink, and a single accent kept for the main action,
//! selection and active state. Radii come from one family (8 for small
//! controls, 12 for buttons, 20 for cards) and spacing from one scale (4, 8,
//! 12, 16, 24, 32, 48).
//!
//! A theme is plain data. An application starts from [`Theme::default`] or
//! [`Theme::dark`], replaces whatever it needs and installs the result with
//! [`set_theme`]; widgets read the installed theme when they measure and
//! paint, so a new theme restyles the whole interface at once.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use crate::color::Color;
use crate::reactive::{Scope, Signal, signal};
use crate::text::{Font, FontWeight};

/// The colours every widget draws with.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    /// The one brand colour: the primary button, selection and active
    /// state. Use it sparingly.
    pub accent: Color,
    /// Text and icons on the accent.
    pub on_accent: Color,
    /// A faint tint of the accent, behind selected items.
    pub accent_soft: Color,
    /// Behind everything.
    pub background: Color,
    /// Cards and controls: one step off the background.
    pub surface: Color,
    /// Recessed areas inside a surface, such as an inactive track.
    pub surface_sunken: Color,
    /// The ink: text, icons and the base of every tint.
    pub text: Color,
    /// Labels, hints and meta text; never for text people read at length.
    pub text_muted: Color,
    /// Hairlines: dividers, card and control outlines.
    pub border: Color,
    /// An outline that must stand out, such as a hovered control's.
    pub border_strong: Color,
    /// Errors and destructive actions.
    pub danger: Color,
    /// Text and icons on `danger`.
    pub on_danger: Color,
    /// Colour of shadows, for elements that opt into elevation.
    pub shadow: Color,
}

impl Palette {
    /// Warm neutrals with a blue accent; the default.
    pub fn light() -> Self {
        Self {
            accent: Color::hex(0x2F5BEA),
            on_accent: Color::WHITE,
            accent_soft: Color::hex(0xEAF0FE),
            background: Color::hex(0xF3F3F1),
            surface: Color::WHITE,
            surface_sunken: Color::hex(0xE9E8E5),
            text: Color::hex(0x1C1B19),
            text_muted: Color::hex(0x6B6A66),
            border: Color::hex(0xE2E1DD),
            border_strong: Color::hex(0xC4C3BF),
            danger: Color::hex(0xC2382B),
            on_danger: Color::WHITE,
            shadow: Color::BLACK,
        }
    }

    /// Near-black grounds with light ink and a lighter accent.
    pub fn dark() -> Self {
        Self {
            accent: Color::hex(0x8FA8FF),
            on_accent: Color::hex(0x0B1640),
            accent_soft: Color::hex(0x1C2440),
            background: Color::hex(0x0B0B0C),
            surface: Color::hex(0x151517),
            surface_sunken: Color::hex(0x232326),
            text: Color::hex(0xEDEDEB),
            text_muted: Color::hex(0x9E9E9A),
            border: Color::hex(0x2A2A2D),
            border_strong: Color::hex(0x45454A),
            danger: Color::hex(0xFF8A7A),
            on_danger: Color::hex(0x3B0A06),
            shadow: Color::BLACK,
        }
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::light()
    }
}

/// A role in the type scale, from largest to smallest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// Large figures and hero text.
    Display,
    /// Screen titles.
    Headline,
    /// Card and section titles.
    Title,
    /// Text people read: lists, descriptions, button labels.
    #[default]
    Body,
    /// Compact text in dense controls such as chips.
    Small,
    /// Labels, captions and meta text; the smallest size.
    Label,
}

/// Size, line height, weight and letter spacing of one type role.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeToken {
    /// Height of the letters, in logical pixels.
    pub size: f32,
    /// Distance between lines, in logical pixels.
    pub line_height: f32,
    /// Strength of the strokes.
    pub weight: FontWeight,
    /// Extra space between letters, in logical pixels; negative tightens.
    pub tracking: f32,
}

const fn token(size: f32, line_height: f32, weight: u16, tracking: f32) -> TypeToken {
    TypeToken {
        size,
        line_height,
        weight: FontWeight(weight),
        tracking,
    }
}

/// The type scale and the font family it is set in.
#[derive(Clone, Debug, PartialEq)]
pub struct Typography {
    /// A family registered with [`register_font`](crate::register_font).
    pub family: String,
    /// For [`TextRole::Display`].
    pub display: TypeToken,
    /// For [`TextRole::Headline`].
    pub headline: TypeToken,
    /// For [`TextRole::Title`].
    pub title: TypeToken,
    /// For [`TextRole::Body`].
    pub body: TypeToken,
    /// For [`TextRole::Small`].
    pub small: TypeToken,
    /// For [`TextRole::Label`].
    pub label: TypeToken,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            family: "sans-serif".into(),
            display: token(48.0, 56.0, 500, -1.0),
            headline: token(28.0, 36.0, 500, -0.4),
            title: token(20.0, 28.0, 500, -0.2),
            body: token(16.0, 24.0, 400, 0.0),
            small: token(14.0, 20.0, 400, 0.0),
            label: token(13.0, 18.0, 500, 0.0),
        }
    }
}

impl Typography {
    /// The size, line height and weight of a role.
    pub fn get(&self, role: TextRole) -> TypeToken {
        match role {
            TextRole::Display => self.display,
            TextRole::Headline => self.headline,
            TextRole::Title => self.title,
            TextRole::Body => self.body,
            TextRole::Small => self.small,
            TextRole::Label => self.label,
        }
    }
}

/// A type role with optional overrides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextStyle {
    /// The role it starts from.
    pub role: TextRole,
    /// Replaces the size of the role.
    pub size: Option<f32>,
    /// Replaces the line height of the role.
    pub line_height: Option<f32>,
    /// Replaces the weight of the role.
    pub weight: Option<FontWeight>,
}

impl TextStyle {
    /// With letters of this size.
    pub fn size(self, size: f32) -> Self {
        Self {
            size: Some(size),
            ..self
        }
    }

    /// With this distance between lines.
    pub fn line_height(self, line_height: f32) -> Self {
        Self {
            line_height: Some(line_height),
            ..self
        }
    }

    /// With strokes of this strength.
    pub fn weight(self, weight: FontWeight) -> Self {
        Self {
            weight: Some(weight),
            ..self
        }
    }
}

impl From<TextRole> for TextStyle {
    fn from(role: TextRole) -> Self {
        Self {
            role,
            ..Default::default()
        }
    }
}

impl TextRole {
    /// The role with letters of this size.
    pub fn size(self, size: f32) -> TextStyle {
        TextStyle::from(self).size(size)
    }

    /// The role with this distance between lines.
    pub fn line_height(self, line_height: f32) -> TextStyle {
        TextStyle::from(self).line_height(line_height)
    }

    /// The role with strokes of this strength.
    pub fn weight(self, weight: FontWeight) -> TextStyle {
        TextStyle::from(self).weight(weight)
    }
}

/// How hover and press tint an interactive element, and how a disabled one
/// fades. Tints step the element's fill toward the ink.
#[derive(Clone, Debug, PartialEq)]
pub struct InteractionTokens {
    /// Opacity of the tint while the mouse is over it.
    pub hover_opacity: f32,
    /// Opacity of the tint while it is pressed.
    pub press_opacity: f32,
    /// Opacity of a whole disabled control.
    pub disabled_opacity: f32,
}

/// Metrics of [`Button`](crate::Button).
#[derive(Clone, Debug, PartialEq)]
pub struct ButtonTokens {
    /// Height of the button.
    pub height: f32,
    /// Space left and right of the label.
    pub padding_x: f32,
    /// Corner radius.
    pub radius: f32,
    /// Text of the label.
    pub label: TextStyle,
}

/// Metrics of [`IconButton`](crate::IconButton).
#[derive(Clone, Debug, PartialEq)]
pub struct IconButtonTokens {
    /// Width and height of the button.
    pub size: f32,
    /// Width and height of the icon.
    pub icon_size: f32,
    /// `None` makes the button round.
    pub radius: Option<f32>,
}

/// Metrics of [`Chip`](crate::Chip).
#[derive(Clone, Debug, PartialEq)]
pub struct ChipTokens {
    /// Height of the chip.
    pub height: f32,
    /// Space at both ends.
    pub padding_x: f32,
    /// Corner radius.
    pub radius: f32,
    /// Width and height of the icon.
    pub icon_size: f32,
    /// Space between the icon and the label.
    pub gap: f32,
    /// Text of the label.
    pub label: TextStyle,
}

/// Metrics of [`Switch`](crate::Switch).
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchTokens {
    /// Width of the track.
    pub width: f32,
    /// Height of the track.
    pub height: f32,
    /// Diameter of the knob.
    pub knob: f32,
    /// How much wider the knob grows while pressed.
    pub knob_stretch: f32,
}

/// Metrics of [`Slider`](crate::Slider).
#[derive(Clone, Debug, PartialEq)]
pub struct SliderTokens {
    /// Thickness of the track.
    pub track_height: f32,
    /// Diameter of the knob.
    pub knob: f32,
    /// `None` gives the knob the surface colour.
    pub knob_color: Option<Color>,
}

/// Metrics of [`TextInput`](crate::TextInput).
#[derive(Clone, Debug, PartialEq)]
pub struct TextInputTokens {
    /// With one line.
    pub height: f32,
    /// Space left and right of the text.
    pub padding_x: f32,
    /// Corner radius.
    pub radius: f32,
    /// The text typed into it.
    pub text: TextStyle,
}

/// Metrics of [`Card`](crate::Card).
#[derive(Clone, Debug, PartialEq)]
pub struct CardTokens {
    /// Corner radius.
    pub radius: f32,
    /// Space around the content.
    pub padding: f32,
    /// Space between the card's children.
    pub gap: f32,
}

/// Metrics of each built-in widget.
#[derive(Clone, Debug, PartialEq)]
pub struct ComponentTokens {
    /// Hover, press and disabled states.
    pub interaction: InteractionTokens,
    /// [`Button`](crate::Button).
    pub button: ButtonTokens,
    /// [`IconButton`](crate::IconButton).
    pub icon_button: IconButtonTokens,
    /// [`Chip`](crate::Chip).
    pub chip: ChipTokens,
    /// [`Switch`](crate::Switch).
    pub switch: SwitchTokens,
    /// [`Slider`](crate::Slider).
    pub slider: SliderTokens,
    /// [`TextInput`](crate::TextInput).
    pub text_input: TextInputTokens,
    /// [`Card`](crate::Card).
    pub card: CardTokens,
}

impl Default for ComponentTokens {
    fn default() -> Self {
        Self {
            interaction: InteractionTokens {
                hover_opacity: 0.08,
                press_opacity: 0.14,
                disabled_opacity: 0.4,
            },
            button: ButtonTokens {
                height: 44.0,
                padding_x: 24.0,
                radius: 12.0,
                label: TextRole::Body.weight(FontWeight::MEDIUM),
            },
            icon_button: IconButtonTokens {
                size: 44.0,
                icon_size: 20.0,
                radius: None,
            },
            chip: ChipTokens {
                height: 32.0,
                padding_x: 12.0,
                radius: 8.0,
                icon_size: 16.0,
                gap: 6.0,
                label: TextRole::Small.weight(FontWeight::MEDIUM),
            },
            switch: SwitchTokens {
                width: 44.0,
                height: 26.0,
                knob: 20.0,
                knob_stretch: 4.0,
            },
            slider: SliderTokens {
                track_height: 6.0,
                knob: 20.0,
                knob_color: None,
            },
            text_input: TextInputTokens {
                height: 44.0,
                padding_x: 12.0,
                radius: 12.0,
                text: TextRole::Body.into(),
            },
            card: CardTokens {
                radius: 20.0,
                padding: 24.0,
                gap: 16.0,
            },
        }
    }
}

/// The complete set of design tokens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    /// The colours.
    pub colors: Palette,
    /// The fonts and sizes of text.
    pub typography: Typography,
    /// The metrics of the widgets.
    pub components: ComponentTokens,
    /// Whether the interface is read from right to left. Every start is then on
    /// the right: rows, alignment, padding, corners and offsets are mirrored,
    /// and so are the controls. What a [`Canvas`](crate::Canvas) draws is not.
    pub right_to_left: bool,
}

impl Theme {
    /// The default theme with the dark palette.
    pub fn dark() -> Self {
        Self {
            colors: Palette::dark(),
            ..Self::default()
        }
    }

    /// Sets the font family of all text.
    pub fn font_family(mut self, family: impl Into<String>) -> Self {
        self.typography.family = family.into();
        self
    }

    /// Sets the direction the interface is read in; see
    /// [`right_to_left`](Self#structfield.right_to_left).
    pub fn right_to_left(mut self, right_to_left: bool) -> Self {
        self.right_to_left = right_to_left;
        self
    }

    /// Turns a share of a width, counted from where text starts, into one counted
    /// from the left, and the other way round.
    pub(crate) fn share_from_left(&self, share: f32) -> f32 {
        if self.right_to_left {
            1.0 - share
        } else {
            share
        }
    }

    /// The font for `style`.
    pub(crate) fn font(&self, style: TextStyle) -> Font {
        let token = self.typography.get(style.role);
        let size = style.size.unwrap_or(token.size);
        Font::new(
            &self.typography.family,
            style.weight.unwrap_or(token.weight),
            size,
        )
        .line_height(self.line_height(style))
        .tracking(token.tracking)
    }

    /// The distance between lines in `style`.
    pub(crate) fn line_height(&self, style: TextStyle) -> f32 {
        let token = self.typography.get(style.role);
        let size = style.size.unwrap_or(token.size);
        style
            .line_height
            .unwrap_or(token.line_height * size / token.size)
    }
}

thread_local! {
    static THEME: RefCell<Rc<Theme>> = RefCell::new(Rc::new(Theme::default()));
    static VERSION: OnceCell<Signal<u64>> = const { OnceCell::new() };
}

fn version() -> Signal<u64> {
    VERSION.with(|v| *v.get_or_init(|| Scope::root().run(|| signal(0))))
}

/// The installed theme.
///
/// Reading it inside a property closure or effect subscribes to theme
/// changes, so colours taken from it follow [`set_theme`].
pub fn theme() -> Rc<Theme> {
    version().with(|_| ());
    THEME.with_borrow(Rc::clone)
}

/// Installs `theme`, then re-lays out and repaints everything.
pub fn set_theme(theme: Theme) {
    THEME.with_borrow_mut(|t| *t = Rc::new(theme));
    version().update(|v| *v += 1);
    crate::tree::invalidate_all();
}
