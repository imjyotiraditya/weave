//! Limits on what a frame may cost, so that it cannot grow unnoticed.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::{load_font, number};
use ruthless::prelude::*;
use ruthless::testing::{FrameCost, TestWindow};

struct Counting;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

/// `grown` is how many bytes more are in use.
fn count(calls: usize, grown: isize) {
    // Fails only while the thread ends.
    let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + calls));
    let _ = LIVE.try_with(|n| n.set(n.get() + grown));
}

// SAFETY: every call goes to the system allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(1, layout.size() as isize);
        // SAFETY: the caller keeps the promises of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(0, -(layout.size() as isize));
        // SAFETY: `ptr` came from the system allocator with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(1, size as isize - layout.size() as isize);
        // SAFETY: as in `dealloc`, and the caller chose a valid size.
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most any of 60 frames takes, once buffers have grown to their size.
fn worst(window: &mut TestWindow, mut step: impl FnMut(i32)) -> (usize, FrameCost) {
    let mut worst = (0, FrameCost::default());
    for i in 0..120 {
        let before = ALLOCATIONS.get();
        step(i);
        let cost = window.frame(0.016);
        let allocations = ALLOCATIONS.get() - before;
        if i >= 60 {
            worst.0 = worst.0.max(allocations);
            worst.1.repainted_pixels = worst.1.repainted_pixels.max(cost.repainted_pixels);
            worst.1.draw_calls = worst.1.draw_calls.max(cost.draw_calls);
            worst.1.geometry_bytes = worst.1.geometry_bytes.max(cost.geometry_bytes);
            worst.1.texture_bytes = worst.1.texture_bytes.max(cost.texture_bytes);
        }
    }
    worst
}

#[test]
fn an_animation_allocates_nothing() {
    let (shift, opacity) = (signal(Point::ZERO), signal(1.0_f32));
    let color = signal(Color::BLACK);
    let mut window = TestWindow::new(400, 300, move || {
        view! {
            Stack(size: Length::Fill) {
                Stack(size: 60, background: color, corners: 10, translate: shift, opacity: opacity)
                Stack(offset: Point::new(200.0, 100.0), size: 40, background: color)
            }
        }
    });
    let (allocations, cost) = worst(&mut window, |i| {
        shift.set(Point::new(i as f32, 0.0));
        opacity.set(0.5 + (i % 2) as f32 / 4.0);
        color.set(Color::rgb(i as u8, 0, 0));
    });
    assert_eq!(allocations, 0);
    // The two boxes and the little between them, not the window.
    assert!(cost.repainted_pixels < 25_000, "{cost:?}");
}

#[test]
fn what_is_covered_is_not_drawn() {
    let color = signal(Color::BLACK);
    let mut window = TestWindow::new(400, 300, move || {
        view! {
            Stack(size: Length::Fill) {
                for i in 0..100 {
                    Stack(offset: Point::new(i as f32, 0.0), size: 50, background: Color::BLACK)
                }
                Stack(size: Length::Fill, background: color)
            }
        }
    });
    let (_, cost) = worst(&mut window, |i| color.set(Color::rgb(i as u8, 0, 0)));
    assert_eq!(cost.repainted_pixels, 400 * 300);
    assert!(cost.geometry_bytes < 400, "{cost:?}");
}

#[test]
fn a_changing_number_costs_its_own_area() {
    load_font();
    let value = signal(0);
    let mut window = TestWindow::new(1280, 768, move || {
        view! {
            Stack(size: Length::Fill) {
                (number(value, 48.0))
                Stack(offset: Point::new(600.0, 300.0), size: 400, background: Color::BLACK)
            }
        }
    });
    let (allocations, cost) = worst(&mut window, |i| value.set(100 + i % 10));
    assert!(allocations <= 30, "{allocations} allocations");
    assert!(cost.repainted_pixels < 6_000, "{cost:?}");
    assert!(cost.draw_calls <= 2 && cost.texture_bytes == 0, "{cost:?}");
}

#[test]
fn a_long_list_costs_what_shows() {
    load_font();
    let cost_of = |rows: usize| {
        let offset = signal(0.0);
        let mut window = TestWindow::new(400, 480, move || {
            let row = |i: usize| view! { Text((i % 10).to_string()) };
            view! { List(rows, 48.0, row, offset: offset, size: Length::Fill) }
        });
        worst(&mut window, |i| offset.set(i as f32 * 4.0))
    };
    let (short, long) = (cost_of(100), cost_of(100_000));
    assert_eq!(short, long);
    assert!(long.1.geometry_bytes < 20_000, "{long:?}");
}

#[test]
fn drawing_meshes_leaks_nothing() {
    let size = signal(0.0_f32);
    let mut window = TestWindow::new(400, 300, move || {
        view! {
            Canvas(size, |cx, &size| {
                let corners = [(0.0, 0.0), (size, 0.0), (0.0, size)];
                let corners = corners.map(|(x, y)| (Point::new(x, y), Color::WHITE));
                cx.mesh(|mesh| mesh.polygon(&corners));
            }, size: Length::Fill)
        }
    });
    let mut draw = |frames: i32| {
        let before = LIVE.get();
        for i in 0..frames {
            size.set(10.0 + (i % 50) as f32);
            window.frame(0.016);
        }
        LIVE.get() - before
    };
    draw(200);
    let growth = draw(2_000);
    assert!(growth < 4_096, "{growth} bytes more after 2000 frames");
}

#[test]
fn turning_a_screen_off_and_on_leaks_nothing() {
    load_font();
    let on = signal(true);
    let value = signal(0);
    let mut window = TestWindow::new(400, 300, move || {
        view! {
            Stack(size: Length::Fill) {
                if on.get() {
                    Column() {
                        (number(value, 32.0))
                        Text(move || value.get().to_string())
                    }
                }
            }
        }
    });
    let mut cycle = |rounds: i32| {
        let before = LIVE.get();
        for i in 0..rounds {
            on.set(i % 2 == 1);
            value.set(i % 10);
            window.frame(0.016);
        }
        LIVE.get() - before
    };
    cycle(200);
    let growth = cycle(2_000);
    assert!(growth < 4_096, "{growth} bytes more after 1000 cycles");
}
