//! An interface that runs for days must not grow.

mod common;

use std::alloc::{GlobalAlloc, Layout as Block, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use common::load_font;
use whiplash::prelude::*;
use whiplash::testing::TestWindow;
use whiplash::{Key, Modifiers, NamedKey};

/// Counts the bytes in use.
struct Counting;

static IN_USE: AtomicIsize = AtomicIsize::new(0);

// SAFETY: every call goes to the allocator of the system unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, block: Block) -> *mut u8 {
        IN_USE.fetch_add(block.size() as isize, Ordering::Relaxed);
        unsafe { System.alloc(block) }
    }

    unsafe fn dealloc(&self, at: *mut u8, block: Block) {
        IN_USE.fetch_sub(block.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(at, block) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[derive(Clone, Copy)]
struct State {
    step: Signal<u32>,
    page: Signal<bool>,
    open: Signal<bool>,
    text: Signal<String>,
    choice: Signal<u32>,
    offset: Signal<f32>,
}

fn screen(state: State) -> impl View {
    let State {
        step,
        page,
        open,
        text,
        choice,
        offset,
    } = state;
    view! {
        Column(padding: 10, gap: 8, size: Length::Fill) {
            Text("Step {step}", style: TextRole::Title)
            Progress(move || (step.get() % 100) as f32 / 100.0)
            TextInput(text)
            Select(choice, options: [(0, "Zero"), (1, "One"), (2, "Two")])
            if page.get() {
                Switch(page, tooltip: "Step {step}")
                for i in 0..step.get() % 5 {
                    Chip("Chip {i}")
                }
            } else {
                Slider(signal(0.5))
                Canvas(step, |cx, &step| {
                    let area = cx.bounds();
                    cx.fill_circle(area.center(), (step % 20) as f32, Color::BLACK);
                }, height: 40)
            }
            List(1000, 20.0, |i| view! { Text("Row {i}") }, weight: 1, width: Length::Fill, offset: offset)
            if open.get() {
                Dialog(on_close: move || open.set(false)) { Text("Step {step}") }
                Menu(on_close: move || open.set(false)) { MenuItem("Step {step}") }
            }
        }
    }
}

fn run(window: &mut TestWindow, state: State, steps: std::ops::Range<u32>) {
    for i in steps {
        state.step.set(i);
        state.page.set(i % 3 == 0);
        state.open.set(i % 7 == 0);
        state.text.set(format!("Text {}", i % 1000));
        state.offset.set((i * 37 % 19_000) as f32);
        if i % 50 == 0 {
            set_theme(
                if i % 100 == 0 {
                    Theme::dark()
                } else {
                    Theme::default()
                }
                .font_family("Ubuntu"),
            );
        }
        window.frame(0.016);
        if i % 11 == 0 {
            window.click(100.0, 100.0);
            window.press(Key::Named(NamedKey::Tab), Modifiers::empty());
            window.press(Key::Named(NamedKey::Enter), Modifiers::empty());
            window.frame(0.016);
            window.press(Key::Named(NamedKey::Escape), Modifiers::empty());
        }
    }
}

#[test]
fn memory_does_not_grow() {
    load_font();
    let state = State {
        step: signal(0),
        page: signal(false),
        open: signal(false),
        text: signal(String::new()),
        choice: signal(0),
        offset: signal(0.0),
    };
    let mut window = TestWindow::new(300, 500, move || screen(state)).with_buffers(2);
    // The same steps each time, so that only what is left behind differs.
    let mut round = || {
        run(&mut window, state, 0..2100);
        IN_USE.load(Ordering::Relaxed)
    };
    let [_, before, .., after] = [(); 5].map(|()| round());
    assert_eq!(after - before, 0, "bytes left behind by 6300 steps");
}
