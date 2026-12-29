//! What must not stop an application or leave wrong pixels.

mod common;

use common::load_font;
use whiplash::prelude::*;
use whiplash::testing::TestWindow;

fn page() -> impl View {
    view! {
        Column(padding: 10, gap: 8, size: Length::Fill) {
            Text("Resized", style: TextRole::Title)
            Row(gap: 8) {
                Button("One", weight: 1)
                Button("Two", weight: 1, kind: ButtonKind::Secondary)
            }
        }
    }
}

#[test]
fn a_resized_window_looks_like_a_new_one() {
    load_font();
    let sizes = [(200, 160, 1.0), (300, 240, 1.5), (260, 90, 1.0)];
    let mut window = TestWindow::new(240, 120, page).with_buffers(2);
    window.frame(0.0);
    let resized = sizes.map(|(width, height, scale)| {
        window.resize(width, height, scale);
        window.frame(0.016);
        window.pixels()
    });
    drop(window);
    for ((width, height, scale), resized) in sizes.into_iter().zip(resized) {
        let mut window = TestWindow::new(1, 1, page).with_buffers(1);
        window.resize(width, height, scale);
        window.frame(0.0);
        assert!(window.pixels() == resized, "{width}x{height} at {scale}");
    }
}

#[test]
fn a_missing_image_leaves_its_place_empty() {
    let root = || {
        view! {
            Column {
                Image("no such file.png", size: 50)
                Image(b"not an image", size: 50)
                Stack(size: 10, background: Color::BLACK)
            }
        }
    };
    let mut window = TestWindow::new(100, 120, root).with_buffers(1);
    window.frame(0.0);
    let pixels = window.pixels();
    let at = |x: usize, y: usize| &pixels[(y * 100 + x) * 4..][..3];
    assert_eq!(at(25, 25), at(90, 5), "the background shows");
    assert_eq!(at(5, 105), [0, 0, 0], "what follows is in place");
}

#[test]
fn text_without_a_font_is_left_out() {
    let root = || view! { Text("Nothing to draw this with") };
    let mut window = TestWindow::new(100, 100, root);
    window.frame(0.0);
    assert_eq!(window.frame(0.016).draw_calls, 0);
}

#[test]
fn a_broken_font_is_an_error() {
    let error = register_font("Broken", FontWeight::REGULAR, b"not a font").unwrap_err();
    assert_eq!(error.kind(), whiplash::ErrorKind::Font);
}

#[test]
fn a_covered_touch_or_a_drag_off_the_window_is_harmless() {
    let level = signal(0.5_f32);
    let mut window = TestWindow::new(100, 40, || view! { Slider(level) });
    window.frame(0.0);
    window.drag(Point::new(50.0, 16.0), Point::new(-500.0, 900.0));
    window.click(f32::NAN, f32::INFINITY);
    window.frame(0.016);
    assert_eq!(level.get_untracked(), 0.0);
}
