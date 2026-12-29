//! What the `view!` syntax and components do once they are drawn.

mod common;

use common::load_font;
use whiplash::prelude::*;
use whiplash::testing::TestWindow;

/// How many pixels are of this colour.
fn count(window: &TestWindow, color: Color) -> usize {
    let pixels = window.pixels();
    let (pixels, _) = pixels.as_chunks::<4>();
    pixels
        .iter()
        .filter(|p| p[..3] == [color.r, color.g, color.b])
        .count()
}

const RED: Color = Color::rgb(255, 0, 0);
const GREEN: Color = Color::rgb(0, 255, 0);
const BLUE: Color = Color::rgb(0, 0, 255);

fn show<V: View>(root: impl FnOnce() -> V) -> TestWindow {
    let mut window = TestWindow::new(100, 100, root).with_buffers(1);
    window.frame(0.0);
    window
}

#[component]
fn Tile(color: Prop<Color>, #[default(10)] side: f32) -> impl View {
    view! { Stack(size: side, background: color) }
}

#[component]
fn Framed(on_press: impl Fn() + 'static, children: Children) -> impl View {
    view! {
        Column(padding: 5, background: BLUE, on_click: on_press) { (children) }
    }
}

#[component]
fn Repeated<T: Clone + 'static>(
    items: Vec<T>,
    color_of: impl Fn(T) -> Color + 'static,
) -> impl View {
    view! {
        Column {
            for item in items.clone() {
                Tile(color: color_of(item))
            }
        }
    }
}

#[test]
fn a_mirrored_row_scrolls_from_the_right() {
    set_theme(Theme::default().right_to_left(true));
    let offset = signal(0.0);
    let mut window = show(move || {
        view! {
            Scroll(layout: Layout::Row, size: Length::Fill, offset: offset) {
                Tile(color: RED, side: 60.0)
                Tile(color: GREEN, side: 60.0)
                Tile(color: BLUE, side: 60.0)
            }
        }
    });
    let shown = |window: &TestWindow| [RED, GREEN, BLUE].map(|color| count(window, color) / 60);
    assert_eq!(shown(&window), [60, 40, 0]);
    window.drag(Point::new(10.0, 10.0), Point::new(50.0, 10.0));
    window.frame(0.0);
    assert!(offset.get() > 0.0, "the content follows the finger");
    offset.set(f32::INFINITY);
    window.frame(0.0);
    window.frame(0.0);
    assert_eq!((offset.get(), shown(&window)), (80.0, [0, 40, 60]));
}

#[test]
fn a_mirrored_slider_starts_on_the_right() {
    set_theme(Theme::default().right_to_left(true));
    let level = signal(0.0);
    let mut window = show(move || view! { Slider(level) });
    window.click(25.0, 10.0);
    assert_eq!(level.get(), 0.75);
}

#[test]
fn a_property_follows_its_signal_or_keeps_its_default() {
    let color = signal(RED);
    let mut window = show(move || {
        view! {
            Row {
                Tile(color: color)
                Tile(color: GREEN, side: 20)
            }
        }
    });
    assert_eq!((count(&window, RED), count(&window, GREEN)), (100, 400));
    color.set(BLUE);
    window.frame(0.016);
    assert_eq!((count(&window, RED), count(&window, BLUE)), (0, 100));
}

#[test]
fn a_component_takes_common_properties_children_and_handlers() {
    let presses = signal(0);
    let press = move || presses.update(|n| *n += 1);
    let mut window = show(move || {
        view! {
            Stack {
                Framed(on_press: press, width: 50, height: 40) {
                    Tile(color: RED)
                    Tile(color: GREEN)
                }
            }
        }
    });
    assert_eq!(count(&window, RED), 100);
    assert_eq!(count(&window, BLUE), 50 * 40 - 200);
    window.click(45.0, 35.0);
    window.frame(0.016);
    assert_eq!(presses.get(), 1);
}

#[test]
fn components_can_be_generic() {
    let window = show(|| {
        let color_of = |on| if on { RED } else { GREEN };
        view! { Repeated(items: vec![true, false, true], color_of: color_of) }
    });
    assert_eq!((count(&window, RED), count(&window, GREEN)), (200, 100));
}

#[test]
fn matches_and_nested_conditions_show_one_branch() {
    let choice = signal(Some(3));
    let small = signal(false);
    let mut window = show(move || {
        view! {
            Row {
                match choice.get() {
                    Some(n) if n > 5 => Tile(color: BLUE),
                    Some(n) => {
                        let side = n as f32 * 10.0;
                        Tile(color: RED, side: side)
                    }
                    None => Tile(color: GREEN),
                }
                if let Some(n) = choice.get() {
                    Stack(width: n, height: 1, background: BLUE)
                } else if small.get() {
                    Tile(color: GREEN, side: 1)
                } else {
                    Tile(color: GREEN, side: 2)
                }
            }
        }
    });
    assert_eq!((count(&window, RED), count(&window, BLUE)), (900, 3));
    choice.set(None);
    window.frame(0.016);
    assert_eq!((count(&window, RED), count(&window, GREEN)), (0, 104));
    small.set(true);
    window.frame(0.016);
    assert_eq!(count(&window, GREEN), 101);
}

#[test]
fn text_shows_the_values_in_it() {
    load_font();
    let speed = signal(7.25);
    let unit = String::from("km/h");
    let (inserted, written) = (
        show({
            let unit = unit.clone();
            move || view! { Text("{{{speed:.1}}} {unit}, {speed.get() * 2.0} {unit.len()}") }
        }),
        show(|| view! { Text("{{7.2}} km/h, 14.5 4") }),
    );
    assert_eq!(inserted.pixels(), written.pixels());
    assert!(inserted.pixels() != show(|| view! { Text("7.2 km/h, 14.5 4") }).pixels());
}
