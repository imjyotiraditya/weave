//! What must not stop an application or leave wrong pixels.

mod common;

use common::load_font;
use whiplash::prelude::*;
use whiplash::testing::TestWindow;
use whiplash::{Key, Modifiers, NamedKey};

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

/// Whatever happens while a menu or a list is open, the window looks as if it
/// had been laid out and drawn from nothing.
#[test]
fn what_opens_beside_a_view_stays_beside_it() {
    load_font();
    let (menu, asking) = (signal(false), signal(false));
    let (items, words, shift) = (signal(3), signal(1), signal(0.0_f32));
    let (scroll, choice) = (signal(0.0_f32), signal(0));
    let root = move || {
        view! {
            Scroll(size: Length::Fill, offset: scroll, padding: 8, padding_top: shift, gap: 8) {
                Row(gap: 8, justify: Justify::End) {
                    Text("{items}", weight: 1)
                    Stack {
                        Button("Edit", tooltip: "{items}", on_click: move || menu.set(true))
                        if menu.get() {
                            Menu(on_close: move || menu.set(false)) {
                                for i in 0..items.get() {
                                    MenuItem(
                                        "{i} {\"word \".repeat(words.get())}",
                                        enabled: i % 3 != 2,
                                        on_click: move || asking.set(i % 2 == 0),
                                    )
                                }
                            }
                        }
                    }
                }
                Select(choice, options: (0..20).map(|i| (i, "long ".repeat(i))))
                if asking.get() {
                    Dialog(on_close: move || asking.set(false)) {
                        Select(choice, options: [(0, "Zero"), (1, "One")])
                    }
                }
                Stack(height: 300)
            }
        }
    };
    let (mut width, mut height) = (240, 200);
    let mut window = TestWindow::new(width, height, root).with_buffers(2);
    let mut state = 7_u32;
    let mut random = move |limit: u32| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) % limit
    };
    let keys = [
        NamedKey::Tab,
        NamedKey::Enter,
        NamedKey::ArrowDown,
        NamedKey::ArrowUp,
        NamedKey::Escape,
    ];
    for step in 0..600 {
        let at = [random(width) as f32, random(height) as f32];
        match random(12) {
            0 => menu.update(|m| *m = !*m),
            1 => items.set(random(9)),
            2 => words.set(random(12) as usize),
            3 => shift.set(random(200) as f32 / 1.5),
            4 => scroll.set(random(200) as f32 / 1.5),
            5 => {
                (width, height) = (1 + random(300), 1 + random(300));
                let scale = [1.0, 1.25, 2.0][random(3) as usize];
                window.resize(width, height, scale);
            }
            6 => {
                let mut theme = Theme::default().font_family("Ubuntu");
                theme.right_to_left = random(2) == 0;
                set_theme(theme);
            }
            7 | 8 => window.click(at[0], at[1]),
            9 => window.hover(at[0], at[1]),
            _ => {
                let key = keys[random(keys.len() as u32) as usize];
                window.press(Key::Named(key), Modifiers::empty());
            }
        }
        window.frame(0.016);
        let pixels = window.pixels();
        assert!(pixels == window.redrawn_pixels(), "step {step} is drawn");
        // Lays out everything again.
        set_theme((*theme()).clone());
        window.frame(0.016);
        assert!(pixels == window.pixels(), "step {step} is laid out");
    }
}
