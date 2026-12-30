//! Compares what is drawn with pictures that were checked by eye.
//!
//! `WHIPLASH_UPDATE_PICTURES=1 cargo test --all-features --test pictures` replaces
//! them.

mod common;

use std::path::Path;
use std::time::Duration;

use common::load_font;
use whiplash::prelude::*;
use whiplash::testing::TestWindow;
use whiplash::{Key, Modifiers, NamedKey};

fn check(name: &str, [width, height]: [u32; 2], mut window: TestWindow) {
    window.frame(0.0);
    let pixels = window.pixels();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/pictures")
        .join(name);
    if std::env::var_os("WHIPLASH_UPDATE_PICTURES").is_some() {
        image::save_buffer(&path, &pixels, width, height, image::ColorType::Rgba8)
            .expect("the picture can be written");
        return;
    }
    let expected = image::open(&path).expect("the picture exists").into_rgba8();
    assert_eq!(expected.dimensions(), (width, height));
    // Another processor may round a colour the other way.
    let differs = |(a, b): (&u8, &u8)| a.abs_diff(*b) > 2;
    let wrong = expected
        .iter()
        .zip(&pixels)
        .filter(|&(a, b)| differs((a, b)));
    let wrong = wrong.count();
    assert_eq!(wrong, 0, "{name}: {wrong} values differ");
}

fn widgets() -> Column {
    let (on, off) = (signal(true), signal(false));
    let level = signal(0.4_f32);
    let mode = signal(1);
    view! {
        Column(padding: 24, gap: 14, size: Length::Fill) {
            Text("Headline", style: TextRole::Headline)
            Text("Body text that is long enough to need a second line in this window.")
            Row(gap: 10, align: Align::Center) {
                Button("Primary")
                Button("Secondary", kind: ButtonKind::Secondary)
                Button("Disabled", enabled: false)
            }
            Row(gap: 10, align: Align::Center) {
                Switch(on)
                Switch(off)
                Chip("Selected", selected: true)
                Chip("Neutral")
            }
            Slider(level)
            Segmented(mode, options: [(0, "Low"), (1, "Medium"), (2, "High")])
            Divider()
            Card(elevation: 6) { Text("A raised card", style: TextRole::Title) }
        }
    }
}

fn show(name: &str, theme: Theme) {
    load_font();
    set_theme(theme.font_family("Ubuntu"));
    let size = [400, 480];
    check(
        name,
        size,
        TestWindow::new(size[0], size[1], widgets).with_buffers(1),
    );
}

/// Text fields, of which the second has the focus and a selected word.
#[test]
fn text_fields() {
    load_font();
    set_theme(Theme::default().font_family("Ubuntu"));
    let note = "A note that takes\nmore than the two lines that show";
    let texts = ["", "Several words", "secret", "Disabled", note];
    let [empty, text, secret, off, note] = texts.map(|text| signal(text.to_owned()));
    let root = move || {
        view! {
            Column(padding: 24, gap: 14, size: Length::Fill) {
                TextInput(empty, placeholder: "Placeholder")
                TextInput(text)
                TextInput(secret, secret: true)
                TextInput(off, enabled: false)
                TextInput(note, lines: 2)
            }
        }
    };
    let mut window = TestWindow::new(300, 350, root).with_buffers(1);
    window.frame(0.0);
    let tab = Key::Named(NamedKey::Tab);
    window.press(tab.clone(), Modifiers::empty());
    window.press(tab, Modifiers::empty());
    let by_word = Modifiers::SHIFT | Modifiers::CONTROL;
    window.press(Key::Named(NamedKey::ArrowLeft), by_word);
    check("text_fields.png", [300, 350], window);
}

#[test]
fn widgets_in_the_light_theme() {
    show("light.png", Theme::default());
}

fn controls() -> impl View {
    let (yes, no) = (signal(true), signal(false));
    let output = signal(2);
    view! {
        Column(padding: 24, gap: 14, size: Length::Fill) {
            Checkbox(yes, "Ticked")
            Checkbox(no, "Not ticked")
            Progress(0.4)
            Select(output, options: [(1, "Speakers"), (2, "Headphones"), (3, "None")])
            Text("Below the list")
        }
    }
}

/// The list opened with the keyboard.
#[test]
fn an_open_list() {
    load_font();
    set_theme(Theme::default().font_family("Ubuntu"));
    let mut window = TestWindow::new(300, 380, controls).with_buffers(1);
    window.frame(0.0);
    window.press(Key::Named(NamedKey::Tab), Modifiers::SHIFT);
    window.press(Key::Named(NamedKey::Enter), Modifiers::empty());
    check("list.png", [300, 380], window);
}

/// The menu opened with the keyboard, above its button and lined up with its
/// end, as neither fits below nor beside the start.
#[test]
fn an_open_menu() {
    load_font();
    set_theme(Theme::default().font_family("Ubuntu"));
    let open = signal(false);
    let root = move || {
        view! {
            Column(padding: 24, justify: Justify::End, align: Align::End, size: Length::Fill) {
                Stack {
                    Button("Edit", on_click: move || open.set(true))
                    if open.get() {
                        Menu(on_close: move || open.set(false)) {
                            MenuItem("Copy", on_click: || {})
                            MenuItem("Paste", enabled: false)
                            Divider()
                            MenuItem("Delete all the items")
                        }
                    }
                }
            }
        }
    };
    let mut window = TestWindow::new(300, 260, root).with_buffers(1);
    window.frame(0.0);
    window.press(Key::Named(NamedKey::Tab), Modifiers::empty());
    window.press(Key::Named(NamedKey::Enter), Modifiers::empty());
    check("menu.png", [300, 260], window);
}

#[test]
fn a_tooltip() {
    load_font();
    set_theme(Theme::default().font_family("Ubuntu"));
    let root = || {
        view! {
            Column(padding: 24, size: Length::Fill) {
                Button("Save", tooltip: "Keeps the changes", on_click: || {})
            }
        }
    };
    let mut window = TestWindow::new(200, 130, root).with_buffers(1);
    window.frame(0.0);
    window.hover(40.0, 40.0);
    std::thread::sleep(Duration::from_millis(550));
    check("tooltip.png", [200, 130], window);
}

#[test]
fn a_dialog() {
    load_font();
    set_theme(Theme::default().font_family("Ubuntu"));
    let root = || {
        view! {
            (controls())
            Dialog {
                Text("Delete all items?", style: TextRole::Title)
                Text("They cannot be brought back.")
                Row(gap: 8) {
                    Button("Delete")
                    Button("Keep", kind: ButtonKind::Secondary)
                }
            }
        }
    };
    let window = TestWindow::new(300, 380, root).with_buffers(1);
    check("dialog.png", [300, 380], window);
}

#[test]
fn widgets_from_right_to_left() {
    show("right_to_left.png", Theme::default().right_to_left(true));
}

#[test]
fn widgets_in_the_dark_theme() {
    show("dark.png", Theme::dark());
}
