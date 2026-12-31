//! Typing into a text field.

mod common;

use common::load_font;
use ruthless::prelude::*;
use ruthless::testing::TestWindow;
use ruthless::{Key, Modifiers, NamedKey};

const NONE: Modifiers = Modifiers::empty();
const CTRL: Modifiers = Modifiers::CONTROL;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// A focused field that holds `text`.
fn field(text: Signal<String>, secret: bool) -> TestWindow {
    load_font();
    set_theme(Theme::default().font_family("Ubuntu"));
    let root = move || {
        view! {
            Column(padding: 10) {
                TextInput(text, placeholder: "Name", secret: secret, focus: signal(true))
            }
        }
    };
    let mut window = TestWindow::new(200, 64, root).with_buffers(2);
    window.frame(0.0);
    window
}

fn check_picture(window: &mut TestWindow) {
    window.frame(0.016);
    assert!(window.pixels() == window.redrawn_pixels());
}

fn named(window: &mut TestWindow, key: NamedKey, modifiers: Modifiers) {
    assert!(window.press(Key::Named(key), modifiers));
    check_picture(window);
}

fn letters(window: &mut TestWindow, text: &str, modifiers: Modifiers) {
    for letter in text.chars() {
        let mut bytes = [0; 4];
        let key = Key::Character(letter.encode_utf8(&mut bytes).into());
        assert!(window.press(key, modifiers));
        check_picture(window);
    }
}

#[test]
fn letters_are_typed_selected_copied_and_brought_back() {
    let text = signal(String::new());
    let mut window = field(text, false);
    letters(&mut window, "one", NONE);
    named(&mut window, NamedKey::Space, NONE);
    letters(&mut window, "two", NONE);
    assert_eq!(text.get(), "one two");
    named(&mut window, NamedKey::ArrowLeft, CTRL | SHIFT);
    letters(&mut window, "c", CTRL);
    named(&mut window, NamedKey::Home, NONE);
    letters(&mut window, "v", CTRL);
    assert_eq!(text.get(), "twoone two");
    letters(&mut window, "z", CTRL);
    assert_eq!(text.get(), "one two");
    letters(&mut window, "ax", CTRL);
    assert_eq!(text.get(), "");
    letters(&mut window, "zz", CTRL);
    letters(&mut window, "z", CTRL | SHIFT);
    letters(&mut window, "v", CTRL);
    assert!(text.get().ends_with("one two"));
    assert!(!window.press(Key::Named(NamedKey::Enter), NONE));
    assert!(!window.press(Key::Named(NamedKey::Escape), NONE));
}

#[test]
fn the_text_follows_its_signal() {
    let text = signal(String::from("first"));
    let mut window = field(text, false);
    text.set("second".into());
    check_picture(&mut window);
    letters(&mut window, "!", NONE);
    assert_eq!(text.get(), "second!");
}

#[test]
fn a_secret_shows_dots_and_is_not_copied() {
    let (text, plain) = (signal(String::from("abcd")), signal(String::from("wxyz")));
    let shown = field(text, true).pixels();
    let mut window = field(plain, true);
    assert!(window.pixels() == shown, "the letters make no difference");
    letters(&mut window, "acxv", CTRL);
    assert_eq!(plain.get(), "wxyz");
    named(&mut window, NamedKey::End, NONE);
    named(&mut window, NamedKey::Backspace, NONE);
    assert_eq!(plain.get(), "wxy");
}

#[test]
fn an_input_method_shows_what_it_composes() {
    let text = signal(String::from("ab"));
    let mut window = field(text, false);
    named(&mut window, NamedKey::ArrowLeft, SHIFT);
    let before = window.pixels();
    window.compose("e\u{301}");
    check_picture(&mut window);
    assert!(window.pixels() != before);
    assert_eq!(text.get(), "a", "it replaces what was selected");
    assert!(window.write("é"));
    check_picture(&mut window);
    assert_eq!(text.get(), "aé");
}

#[test]
fn the_pointer_places_the_caret_and_selects() {
    let text = signal(String::from("one two"));
    let mut window = field(text, false);
    window.click(24.0, 32.0);
    letters(&mut window, "<", NONE);
    window.click(185.0, 32.0);
    letters(&mut window, ">", NONE);
    assert_eq!(text.get(), "<one two>");
    window.click(50.0, 32.0);
    window.click(50.0, 32.0);
    check_picture(&mut window);
    letters(&mut window, "-", NONE);
    assert_eq!(text.get(), "<- two>");
    window.drag(Point::new(24.0, 32.0), Point::new(500.0, 32.0));
    check_picture(&mut window);
    letters(&mut window, "x", NONE);
    assert_eq!(text.get(), "x");
}

#[test]
fn arrows_follow_text_that_goes_to_the_left() {
    let text = signal("אבג".to_owned());
    let mut window = field(text, false);
    named(&mut window, NamedKey::Home, NONE);
    named(&mut window, NamedKey::ArrowLeft, NONE);
    letters(&mut window, "1", NONE);
    assert_eq!(text.get(), "א1בג");
    named(&mut window, NamedKey::ArrowRight, NONE);
    named(&mut window, NamedKey::ArrowRight, SHIFT);
    letters(&mut window, "ד", NONE);
    assert_eq!(text.get(), "ד1בג");
}

/// A focused field of three lines.
fn note(text: Signal<String>) -> TestWindow {
    load_font();
    set_theme(Theme::default().font_family("Ubuntu"));
    let root = move || {
        view! {
            Column(padding: 10) { TextInput(text, lines: 3, focus: signal(true)) }
        }
    };
    let mut window = TestWindow::new(200, 112, root).with_buffers(2);
    window.frame(0.0);
    window
}

#[test]
fn several_lines_wrap_and_are_moved_through() {
    let text = signal(String::new());
    let mut window = note(text);
    letters(&mut window, "abcd", NONE);
    named(&mut window, NamedKey::Enter, NONE);
    letters(&mut window, "e", NONE);
    named(&mut window, NamedKey::Enter, NONE);
    letters(&mut window, "abcd", NONE);
    assert_eq!(text.get(), "abcd\ne\nabcd");
    // The caret goes back to where it came from after the short line.
    named(&mut window, NamedKey::ArrowUp, NONE);
    named(&mut window, NamedKey::ArrowUp, NONE);
    letters(&mut window, "1", NONE);
    named(&mut window, NamedKey::Home, SHIFT);
    letters(&mut window, "x", NONE);
    assert_eq!(text.get(), "x\ne\nabcd");
    named(&mut window, NamedKey::PageDown, NONE);
    named(&mut window, NamedKey::End, NONE);
    named(&mut window, NamedKey::ArrowDown, NONE);
    letters(&mut window, "!", NONE);
    assert_eq!(text.get(), "x\ne\nabcd!");
    window.drag(Point::new(24.0, 60.0), Point::new(24.0, 90.0));
    check_picture(&mut window);
    letters(&mut window, "y", NONE);
    assert_eq!(text.get(), "x\nyabcd!", "dragging over lines selects them");
}

#[test]
fn lines_that_do_not_fit_scroll_with_the_caret() {
    let text = signal("words that wrap ".repeat(20));
    let mut window = note(text);
    window.frame(0.016);
    let end = window.pixels();
    named(&mut window, NamedKey::Home, CTRL);
    let start = window.pixels();
    assert!(start != end);
    named(&mut window, NamedKey::End, CTRL);
    assert!(window.pixels() == end);
    named(&mut window, NamedKey::Home, CTRL | SHIFT);
    assert!(window.pixels() != start, "what is selected shows");
    named(&mut window, NamedKey::Backspace, NONE);
    assert_eq!(text.get(), "");
}

#[test]
fn a_long_text_keeps_the_caret_in_view() {
    let text = signal("wide ".repeat(40));
    let mut window = field(text, false);
    let end = window.pixels();
    named(&mut window, NamedKey::Home, NONE);
    let start = window.pixels();
    assert!(start != end);
    named(&mut window, NamedKey::End, NONE);
    assert!(window.pixels() == end);
    // Typing costs the field and not the window.
    letters(&mut window, "a", NONE);
    window.press(Key::Character("b".into()), NONE);
    let cost = window.frame(0.016);
    assert!(cost.repainted_pixels <= 180 * 44, "{cost:?}");
}
