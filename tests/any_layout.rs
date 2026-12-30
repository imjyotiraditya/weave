//! Any tree of views, changed in any way, looks as if it had been built so.

mod common;

use common::{load_font, random_numbers};
use whiplash::prelude::*;
use whiplash::testing::TestWindow;

/// Views with three children each, as in a heap: those of `i` start at
/// `3 * i + 1`.
const VIEWS: usize = 40;

/// Numbers that choose the properties of one view.
#[derive(Clone, Copy)]
struct Look {
    size: Signal<u32>,
    limits: Signal<u32>,
    arrangement: Signal<u32>,
    space: Signal<u32>,
    placement: Signal<u32>,
    paint: Signal<u32>,
    content: Signal<u32>,
}

impl Look {
    fn new() -> Self {
        let [size, limits, arrangement, space, placement, paint, content] =
            [(); 7].map(|()| signal(0));
        Self {
            size,
            limits,
            arrangement,
            space,
            placement,
            paint,
            content,
        }
    }

    fn change(&self, random: &mut impl FnMut(u32) -> u32) {
        let all = [
            self.size,
            self.limits,
            self.arrangement,
            self.space,
            self.placement,
            self.paint,
            self.content,
        ];
        all[random(7) as usize].set(random(1 << 20));
    }
}

/// One of `choices`, by the digit of `number` at `place`.
fn pick<T: Copy>(number: Signal<u32>, place: u32, choices: &[T]) -> T {
    choices[(number.get() >> (3 * place)) as usize % 8 % choices.len()]
}

fn length(number: Signal<u32>, place: u32) -> Length {
    let choices = [
        Length::Auto,
        Length::Auto,
        Length::Fill,
        Length::Px(0.0),
        Length::Px(33.3),
        Length::Px(90.0),
        Length::Px(1000.0),
    ];
    pick(number, place, &choices)
}

fn branch(looks: &'static [Look], i: usize) -> Column {
    let Look {
        size,
        limits,
        arrangement,
        space,
        placement,
        paint,
        content,
    } = looks[i];
    let justify = [
        Justify::Start,
        Justify::Center,
        Justify::End,
        Justify::SpaceBetween,
        Justify::SpaceAround,
        Justify::SpaceEvenly,
    ];
    let align = [Align::Start, Align::Center, Align::End, Align::Stretch];
    let layout = [Layout::Column, Layout::Row, Layout::Stack, Layout::Contents];
    let colors = [
        Color::TRANSPARENT,
        Color::hex(0xc0_392b),
        Color::hex(0x29_80b9),
        Color::rgba(20, 160, 90, 120),
    ];
    let border = move || Border::new(pick(paint, 1, &[0.0, 1.0, 3.5]), pick(paint, 2, &colors));
    let shift = move || {
        let along = [0.0, 0.0, 0.0, -7.0, 12.4];
        Point::new(pick(placement, 0, &along), pick(placement, 1, &along))
    };
    let view = view! {
        Column(
            width: move || length(size, 0),
            height: move || length(size, 1),
            min_width: move || pick(limits, 0, &[0.0, 0.0, 20.0, 70.5]),
            min_height: move || pick(limits, 1, &[0.0, 0.0, 20.0, 70.5]),
            max_width: move || pick(limits, 2, &[f32::INFINITY, f32::INFINITY, 0.0, 50.0]),
            max_height: move || pick(limits, 3, &[f32::INFINITY, f32::INFINITY, 0.0, 50.0]),
            layout: move || pick(arrangement, 0, &layout),
            justify: move || pick(arrangement, 1, &justify),
            align: move || pick(arrangement, 2, &align),
            gap: move || pick(space, 0, &[0.0, 5.0, 7.7]),
            weight: move || pick(space, 1, &[0.0, 0.0, 1.0, 2.5]),
            padding_start: move || pick(space, 2, &[0.0, 3.0, 11.1]),
            padding_top: move || pick(space, 3, &[0.0, 3.0, 11.1]),
            translate: shift,
            opacity: move || pick(placement, 2, &[1.0, 1.0, 1.0, 0.5, 0.0]),
            enabled: move || pick(placement, 3, &[true, true, false]),
            clip: move || pick(paint, 3, &[false, false, true]),
            background: move || pick(paint, 0, &colors),
            border: border,
            corners: move || Corners::all(pick(paint, 4, &[0.0, 6.0, 40.0])),
            elevation: move || pick(paint, 5, &[0.0, 0.0, 0.0, 4.0]),
        ) {
            if pick(content, 0, &[false, true]) {
                Text(move || "some words ".repeat(pick(content, 1, &[0, 1, 2, 5])))
            }
            for child in 0..pick(content, 2, &[0, 1, 2, 3]) {
                if 3 * i + 1 + child < VIEWS {
                    (branch(looks, 3 * i + 1 + child))
                }
            }
        }
    };
    match i % 7 {
        6 => view.offset(move || Point::new(pick(placement, 4, &[0.0, 25.5, -4.0]), 9.0)),
        _ => view,
    }
}

#[test]
fn any_change_looks_like_a_new_layout() {
    load_font();
    set_theme(Theme::default().font_family("Ubuntu"));
    let looks: Vec<_> = (0..VIEWS).map(|_| Look::new()).collect();
    let looks: &'static [Look] = looks.leak();
    // The first has three children, and stays in view as it is.
    looks[0].content.set(3 << 6);
    let mut random = random_numbers(7);
    let mut change = move || looks[1 + random(VIEWS as u32 - 1) as usize].change(&mut random);
    (0..200).for_each(|_| change());
    let mut random = random_numbers(8);
    let mut window = TestWindow::new(220, 220, || branch(looks, 0)).with_buffers(2);
    for step in 0..400 {
        for _ in 0..=random(3) {
            change();
        }
        if random(20) == 0 {
            let mut theme = Theme::default().font_family("Ubuntu");
            theme.right_to_left = random(2) == 0;
            set_theme(theme);
        }
        window.frame(0.016);
        let pixels = window.pixels();
        assert!(pixels == window.redrawn_pixels(), "step {step} is drawn");
        // Lays out everything again.
        set_theme((*theme()).clone());
        window.frame(0.0);
        assert!(pixels == window.pixels(), "step {step} is laid out");
    }
}

#[test]
fn what_a_view_cut_off_shows_once_it_does_not() {
    let clip = signal(true);
    let root = move || {
        view! {
            Column(size: Length::Fill) {
                Stack(size: 20, clip: clip) {
                    Stack(size: 10, translate: Point::new(50.0, 50.0), background: Color::BLACK)
                }
            }
        }
    };
    let mut window = TestWindow::new(100, 100, root).with_buffers(1);
    window.frame(0.0);
    let black = |window: &TestWindow| window.pixels()[(55 * 100 + 55) * 4] == 0;
    assert!(!black(&window));
    clip.set(false);
    window.frame(0.016);
    assert!(black(&window));
}

#[test]
fn no_number_stops_the_application() {
    load_font();
    let numbers = [
        0.0,
        -5.0,
        30.0,
        1e-30,
        1e30,
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    let n: [Signal<f32>; 12] = std::array::from_fn(|_| signal(10.0));
    let root = move || {
        view! {
            Scroll(size: Length::Fill, gap: n[0], offset: n[1]) {
                Row(width: move || Length::Px(n[2].get()), min_width: n[3], max_width: n[4]) {
                    Text("Some words", style: move || TextRole::Body.size(n[6].get()), weight: n[5], padding: move || Insets::all(n[6].get()))
                    Stack(
                        size: 20,
                        background: Color::BLACK,
                        border: move || Border::new(n[7].get(), Color::WHITE),
                        corners: move || Corners::all(n[8].get()),
                        elevation: n[9],
                        translate: move || Point::new(n[10].get(), n[11].get()),
                        opacity: n[5],
                    )
                }
                Slider(n[1])
                Progress(n[2])
                List(3, 20.0, |i| view! { Text("{i}") }, offset: n[3], height: 50)
            }
        }
    };
    let mut window = TestWindow::new(100, 100, root).with_buffers(2);
    let mut random = random_numbers(7);
    for _ in 0..500 {
        n[random(12) as usize].set(numbers[random(numbers.len() as u32) as usize]);
        window.frame(0.016);
    }
}
