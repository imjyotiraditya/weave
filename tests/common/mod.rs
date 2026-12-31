use ruthless::prelude::*;
use ruthless::{Align, Anchor, Font, PaintContext};

pub fn load_font() {
    let font = epaint_default_fonts::UBUNTU_LIGHT;
    register_font("Ubuntu", FontWeight::REGULAR, font).expect("the font is valid");
}

/// Text drawn on a canvas, which has no layout to change.
#[allow(dead_code, reason = "not every test uses it")]
pub fn number(value: Signal<i32>, size: f32) -> impl View {
    let draw = move |cx: &mut PaintContext<'_>, value: &i32| {
        let font = Font::new("Ubuntu", FontWeight::REGULAR, size);
        let top_left = Anchor::new(Align::Start, Align::Start);
        let at = cx.bounds().origin;
        cx.text(at, top_left, &value.to_string(), &font, Color::BLACK);
    };
    view! { Canvas(value, draw) }
}

/// Repeatable numbers below a limit.
#[allow(dead_code, reason = "not every test uses it")]
pub fn random_numbers(seed: u32) -> impl FnMut(u32) -> u32 {
    let mut state = seed;
    move |limit| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) % limit
    }
}
