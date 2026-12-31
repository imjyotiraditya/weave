//! Moving the focus and using an interface with the keyboard.

use ruthless::prelude::*;
use ruthless::testing::TestWindow;
use ruthless::{Key, Modifiers, NamedKey};

const NONE: Modifiers = Modifiers::empty();
const TAB: Key = Key::Named(NamedKey::Tab);
const ENTER: Key = Key::Named(NamedKey::Enter);

fn window<V: View>(root: impl FnOnce() -> V) -> TestWindow {
    let mut window = TestWindow::new(200, 100, root).with_buffers(2);
    window.frame(0.0);
    window
}

/// Presses a key and draws the next frame, which must look like one drawn from
/// nothing.
fn press(window: &mut TestWindow, key: Key, modifiers: Modifiers) -> bool {
    let used = window.press(key, modifiers);
    window.frame(0.016);
    assert!(window.pixels() == window.redrawn_pixels());
    used
}

#[test]
fn tab_goes_through_what_can_be_clicked() {
    let clicked = signal(Vec::new());
    let mut window = window(move || {
        view! {
            Row(padding: 10, gap: 10) {
                for i in 0..4 {
                    Stack(size: 20, enabled: i != 1, on_click: move || clicked.update(|c| c.push(i)))
                }
                Stack(size: 20)
            }
        }
    });
    let plain = window.pixels();
    assert!(!press(&mut window, ENTER, NONE), "nothing has the focus");
    for modifiers in [NONE, NONE, NONE, NONE, Modifiers::SHIFT, Modifiers::SHIFT] {
        assert!(press(&mut window, TAB, modifiers));
        assert!(window.pixels() != plain, "a ring shows the focus");
        assert!(press(&mut window, ENTER, NONE));
    }
    assert_eq!(clicked.get(), [0, 2, 3, 0, 3, 2]);
    window.click(150.0, 90.0);
    window.frame(0.016);
    assert!(window.pixels() == plain, "a press elsewhere ends the focus");
}

#[test]
fn keys_go_from_the_focused_view_outwards() {
    let (level, seen) = (signal(0.5_f32), signal(0));
    let mut window = window(move || {
        let outer = move |event: &ruthless::KeyEvent| {
            seen.update(|n| *n += i32::from(event.pressed));
            false
        };
        view! { Column(padding: 10, on_key: outer) { Slider(level) } }
    });
    press(&mut window, TAB, NONE);
    assert!(press(&mut window, Key::Named(NamedKey::End), NONE));
    assert_eq!((level.get(), seen.get()), (1.0, 0));
    assert!(!press(&mut window, Key::Named(NamedKey::Escape), NONE));
    assert_eq!((level.get(), seen.get()), (1.0, 1));
}

#[test]
fn the_focus_follows_its_signal_and_scrolls_into_view() {
    let (focused, offset) = (signal(true), signal(0.0));
    let shown = signal(true);
    let mut window = window(move || {
        view! {
            Scroll(size: Length::Fill, offset: offset) {
                Stack(size: 20, on_click: || {})
                Stack(height: 300)
                if shown.get() {
                    Stack(size: 20, focus: focused)
                }
            }
        }
    });
    window.frame(0.016);
    assert_eq!(offset.get(), 240.0);
    press(&mut window, TAB, NONE);
    assert!(!focused.get());
    assert_eq!(offset.get(), 0.0);
    focused.set(true);
    window.frame(0.016);
    window.frame(0.016);
    assert_eq!(offset.get(), 240.0);
    shown.set(false);
    window.frame(0.016);
    assert!(press(&mut window, TAB, NONE), "the focus starts again");
}

#[test]
fn a_disabled_group_takes_no_input() {
    let (enabled, clicks) = (signal(false), signal(0));
    let mut window = window(move || {
        view! {
            Column(enabled: enabled) {
                Stack(size: 20, on_click: move || clicks.update(|n| *n += 1))
            }
        }
    });
    window.click(10.0, 10.0);
    assert!(!press(&mut window, TAB, NONE));
    enabled.set(true);
    window.frame(0.016);
    window.click(10.0, 10.0);
    assert!(press(&mut window, TAB, NONE));
    assert!(press(&mut window, ENTER, NONE));
    assert_eq!(clicks.get(), 2);
}
