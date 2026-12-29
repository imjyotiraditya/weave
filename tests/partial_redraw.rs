//! Drawing only what changed must look the same as drawing everything.

mod common;

use common::{load_font, number};
use whiplash::prelude::*;
use whiplash::testing::TestWindow;

/// Everything on screen that a test changes.
#[derive(Clone, Copy)]
struct State {
    value: Signal<i32>,
    text: Signal<String>,
    shift: Signal<Point>,
    opacity: Signal<f32>,
    scroll: Signal<f32>,
    rows: Signal<usize>,
    shown: Signal<bool>,
    color: Signal<Color>,
}

impl State {
    fn new() -> Self {
        Self {
            value: signal(0),
            text: signal("Ready".to_owned()),
            shift: signal(Point::ZERO),
            opacity: signal(1.0),
            scroll: signal(0.0),
            rows: signal(100),
            shown: signal(true),
            color: signal(Color::BLACK),
        }
    }

    /// Changes one or two things, chosen by `random`.
    fn change(&self, random: &mut impl FnMut(u32) -> u32) {
        for _ in 0..=random(2) {
            match random(8) {
                0 => self.value.set(random(1000) as i32),
                1 => self.text.set("wide ".repeat(random(6) as usize)),
                2 => self.shift.set(Point::new(
                    random(300) as f32 / 3.0 - 20.0,
                    random(200) as f32 / 3.0 - 20.0,
                )),
                3 => self.opacity.set(random(5) as f32 / 4.0),
                4 => self.scroll.set(random(3000) as f32 / 3.0),
                5 => self.rows.set(random(60) as usize),
                6 => self.shown.update(|s| *s = !*s),
                _ => self.color.set(Color::hex(random(0xff_ffff))),
            }
        }
    }

    fn view(self) -> Column {
        let State {
            value,
            text,
            shift,
            opacity,
            scroll,
            rows,
            shown,
            color,
        } = self;
        let row = move |i| {
            view! {
                Row(gap: 6, align: Align::Center) {
                    Stack(size: 14, background: color, corners: 7)
                    Text(format!("Row {i}"))
                }
            }
        };
        view! {
            Column(padding: 10, gap: 6, size: Length::Fill) {
                Text(text)
                Row(gap: 8) {
                    Card() { Text("Card") }
                    Stack(size: 50, background: color, corners: 12, elevation: 4, translate: shift,
                          opacity: opacity) {
                        (number(value, 24.0))
                    }
                    if shown.get() {
                        Button("Press", on_click: move || value.update(|v| *v += 1))
                    }
                }
                List(rows, 22.0, row, offset: scroll, height: 110, width: Length::Fill)
                Slider(opacity)
            }
        }
    }
}

/// Repeatable numbers below a limit.
fn random_numbers(seed: u32) -> impl FnMut(u32) -> u32 {
    let mut state = seed;
    move |limit| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) % limit
    }
}

#[test]
fn every_number_of_buffers_shows_the_same() {
    for buffers in 1..=4 {
        let state = State::new();
        load_font();
        let mut window = TestWindow::new(260, 280, move || state.view()).with_buffers(buffers);
        let mut random = random_numbers(buffers as u32);
        let mut whole = 0;
        for step in 0..100 {
            state.change(&mut random);
            let cost = window.frame(0.016);
            whole += usize::from(cost.repainted_pixels == 260 * 280);
            assert!(
                window.pixels() == window.redrawn_pixels(),
                "frame {step} with {buffers} buffers"
            );
        }
        // Each buffer once, and changes that do cover most of the window.
        assert!(whole < 25, "{whole} of 100 frames were drawn in full");
    }
}

#[test]
fn a_frame_without_changes_costs_nothing() {
    load_font();
    let state = State::new();
    let mut window = TestWindow::new(260, 280, move || state.view());
    window.frame(0.0);
    for _ in 0..3 {
        state.value.set(0);
        state.opacity.set(1.0);
        state.text.set("Ready".to_owned());
        assert_eq!(window.frame(0.016), Default::default());
    }
}
