//! What opens above the rest of the interface.

mod common;

use common::load_font;
use whiplash::prelude::*;
use whiplash::testing::TestWindow;
use whiplash::{Key, Modifiers, NamedKey};

fn press(window: &mut TestWindow, key: NamedKey) {
    window.press(Key::Named(key), Modifiers::empty());
    window.frame(0.0);
}

fn click(window: &mut TestWindow, x: f32, y: f32) {
    window.click(x, y);
    window.frame(0.0);
}

/// A button over the whole window that opens a dialog with a button in it.
struct Asking {
    window: TestWindow,
    open: Signal<bool>,
    below: Signal<i32>,
    answers: Signal<i32>,
    focused: Signal<bool>,
}

fn asking() -> Asking {
    let (open, below, answers) = (signal(false), signal(0), signal(0));
    let focused = signal(false);
    let root = move || {
        let press = move || {
            below.update(|b| *b += 1);
            open.set(true);
        };
        view! {
            Column(size: Length::Fill) {
                Stack(size: Length::Fill, focus: focused, on_click: press)
                if open.get() {
                    Dialog(on_close: move || open.set(false)) {
                        Stack(size: 50, on_click: move || answers.update(|a| *a += 1))
                    }
                }
            }
        }
    };
    let mut window = TestWindow::new(300, 300, root);
    window.frame(0.0);
    Asking {
        window,
        open,
        below,
        answers,
        focused,
    }
}

#[test]
fn a_dialog_covers_what_is_below() {
    let Asking {
        mut window,
        open,
        below,
        answers,
        ..
    } = asking();
    click(&mut window, 10.0, 10.0);
    assert!(open.get());
    click(&mut window, 150.0, 150.0);
    assert_eq!((below.get(), answers.get()), (1, 1));
    // On the card, beside the button.
    click(&mut window, 115.0, 115.0);
    assert!(open.get());
    click(&mut window, 10.0, 10.0);
    assert_eq!((open.get(), below.get()), (false, 1));
    click(&mut window, 10.0, 10.0);
    assert_eq!((open.get(), below.get()), (true, 2));
}

#[test]
fn a_dialog_keeps_the_focus_and_gives_it_back() {
    let Asking {
        mut window,
        open,
        below,
        answers,
        focused,
    } = asking();
    press(&mut window, NamedKey::Tab);
    press(&mut window, NamedKey::Enter);
    assert_eq!((open.get(), focused.get()), (true, false));
    press(&mut window, NamedKey::Enter);
    for _ in 0..3 {
        press(&mut window, NamedKey::Tab);
        press(&mut window, NamedKey::Enter);
    }
    assert_eq!((below.get(), answers.get()), (1, 3));
    press(&mut window, NamedKey::Escape);
    assert_eq!((open.get(), focused.get()), (false, true));
}

#[test]
fn a_field_in_a_dialog_can_take_the_focus() {
    load_font();
    let (open, name) = (signal(false), signal(String::new()));
    let mut window = TestWindow::new(300, 300, move || {
        view! {
            Stack(size: 100, on_click: move || open.set(true))
            if open.get() {
                Dialog { TextInput(name, focus: signal(true)) }
            }
        }
    });
    window.frame(0.0);
    press(&mut window, NamedKey::Tab);
    press(&mut window, NamedKey::Enter);
    window.press(Key::Character("a".into()), Modifiers::empty());
    assert_eq!(name.get(), "a");
    // Nothing says what closing it would do.
    press(&mut window, NamedKey::Escape);
    click(&mut window, 5.0, 5.0);
    assert!(open.get());
}

fn output(choice: Signal<i32>) -> impl View {
    view! {
        Column(padding: 10) {
            Select(choice, options: [(1, "Speakers"), (2, "Headphones"), (3, "None")])
        }
    }
}

#[test]
fn a_list_is_used_with_the_pointer() {
    load_font();
    let choice = signal(1);
    let mut window = TestWindow::new(300, 300, move || output(choice));
    window.frame(0.0);
    // The rows are as high as the field, 44, and start 4 + 6 below it.
    let row = |i: usize| 10.0 + 44.0 + 10.0 + 44.0 * i as f32 + 22.0;
    click(&mut window, 100.0, 30.0);
    click(&mut window, 100.0, row(1));
    assert_eq!(choice.get(), 2);
    click(&mut window, 100.0, row(2));
    assert_eq!(choice.get(), 2, "the list is closed");
    click(&mut window, 100.0, 30.0);
    click(&mut window, 100.0, 290.0);
    click(&mut window, 100.0, row(2));
    assert_eq!(choice.get(), 2, "a press beside the list closes it");
}

#[test]
fn a_list_is_used_with_the_keyboard() {
    load_font();
    let choice = signal(1);
    let mut window = TestWindow::new(300, 300, move || output(choice));
    window.frame(0.0);
    press(&mut window, NamedKey::Tab);
    press(&mut window, NamedKey::Enter);
    press(&mut window, NamedKey::ArrowDown);
    press(&mut window, NamedKey::Enter);
    assert_eq!(choice.get(), 2);
    // The field has the focus again, and the list opens at the choice.
    press(&mut window, NamedKey::Enter);
    press(&mut window, NamedKey::ArrowDown);
    press(&mut window, NamedKey::Escape);
    assert_eq!(choice.get(), 2);
    press(&mut window, NamedKey::Enter);
    press(&mut window, NamedKey::ArrowDown);
    press(&mut window, NamedKey::Enter);
    assert_eq!(choice.get(), 3);
}
