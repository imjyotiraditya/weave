use whiplash::prelude::*;
use whiplash::{Align, Anchor, Font, PaintContext};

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
