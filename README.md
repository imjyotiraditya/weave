# Ruthless

[![CI](https://github.com/imjyotiraditya/ruthless/actions/workflows/ci.yml/badge.svg)](https://github.com/imjyotiraditya/ruthless/actions/workflows/ci.yml)

A small declarative GUI toolkit for Rust, for desktops and embedded Linux.

The interface is built once, as a tree of views. When a value changes, only the
properties that read it are updated, and only the pixels that differ are drawn
again. While nothing changes, nothing runs.

<p>
  <img src="tests/pictures/light.png" width="320" alt="Buttons, switches, a slider and a card in the light theme">
  <img src="tests/pictures/dark.png" width="320" alt="The same widgets in the dark theme">
</p>

- Views are written in Rust with `view!`, and checked by the compiler.
- Draws with Direct3D 11 on Windows, WebGL 2 in the browser and OpenGL on Linux,
  or with the processor alone on a device without a GPU.
- Runs on Windows, on Linux with Wayland or X11, and in the browser.
- Widgets for forms, menus, dialogs and long lists, in a light and a dark theme.
- Keyboard, touch, input methods, screen readers and right-to-left languages.
- Views can be tested without a window.

Ruthless is young. The interface of the crate may still change between versions, and
the [known limits](#known-limits) say what is missing.

## Getting started

```toml
[dependencies]
ruthless = "0.1"
```

It needs Rust 1.95 or later. A window with a counter:

```rust
use ruthless::prelude::*;

fn main() -> Result<(), ruthless::Error> {
    register_font("Inter", FontWeight::REGULAR, include_bytes!("Inter-Regular.ttf"))?;
    set_theme(Theme::default().font_family("Inter"));

    App::new("Counter").size(480.0, 320.0).run(|| {
        let count = signal(0);
        view! {
            Column(padding: 24, gap: 16) {
                Text("Pressed {count} times", style: TextRole::Headline)
                Row(gap: 8) {
                    Button("Press", on_click: move || count.update(|c| *c += 1))
                    Button("Reset", kind: ButtonKind::Secondary, on_click: move || count.set(0))
                }
            }
        }
    })
}
```

Ruthless bundles no fonts, so register the ones your theme uses.

The examples show more:

```sh
cargo run --release --example gallery     # the widgets
cargo run --release --example languages   # changes its language while it runs
cargo run --release --example remote      # values from another thread
```

They load Noto Sans from `/usr/share/fonts/truetype/noto`. Elsewhere, set
`RUTHLESS_FONT_DIR` to a directory with `NotoSans-Regular.ttf` and
`NotoSans-Bold.ttf`.

The [documentation](https://docs.rs/ruthless) describes every public item and the
whole syntax of `view!`.

## Writing views

A view has its properties in parentheses, by name, and its children in braces.
`if`, `match` and `for` work as in Rust, and follow the signals they read:

```rust
#[component]
fn Heating(on: Signal<bool>, target: Signal<f32>, #[default(12)] spacing: f32) -> impl View {
    view! {
        Column(gap: spacing) {
            Row(gap: spacing, align: Align::Center) {
                Text("Heating", weight: 1)
                Switch(on)
            }
            if on.get() {
                Text("{16.0 + target.get() * 12.0:.0} °C", style: TextRole::Title)
                Slider(target)
            } else {
                Text("Off")
            }
        }
    }
}
```

A component is used like any other view, as `Heating(on: on, target: level)`, and
also takes the properties that all views share, such as `padding`.

A property takes a value, a `Signal` or a closure, and the last two keep it up
to date. Other threads write to a signal through its `sender()`.

| | |
|---|---|
| Layout | `Row`, `Column`, `Stack`, `Scroll`, `List`, `Spacer` |
| Content | `Text`, `Image`, `Icon`, `Canvas` |
| Controls | `Button`, `IconButton`, `Switch`, `Checkbox`, `Slider`, `Segmented`, `Select`, `Chip`, `TextInput` |
| Surfaces | `Card`, `Dialog`, `Menu`, `Divider`, `Progress` |
| Time | `ticker`, `transition`, `timer`, `Signal::stale_after` |

All widgets work with the keyboard: Tab moves the focus. `enabled`, `focus`,
`on_key` and `tooltip` are properties of every view. `Theme::right_to_left`
mirrors the interface for languages written that way.

With the feature `accessibility` screen readers can read and use the interface;
`description` names what has no text, such as an icon.

## Testing

With the feature `testing`, `TestWindow` runs a view without a window or a GPU:

```rust
use ruthless::prelude::*;
use ruthless::testing::TestWindow;

#[test]
fn a_press_counts() {
    let count = signal(0);
    let mut window = TestWindow::new(200, 100, move || view! {
        Stack(size: 50, on_click: move || count.update(|c| *c += 1))
    });
    window.frame(0.0);
    window.click(20.0, 20.0);
    assert_eq!(count.get(), 1);
}
```

## Embedded Linux

A device usually needs one renderer and one window system:

```toml
ruthless = { version = "0.1", default-features = false, features = ["software", "wayland"] }
```

- **`gpu`** needs OpenGL 2.1, OpenGL ES 2.0, or later. It suits screens where
  large areas move.
- **`software`** loads no graphics driver, which saves most of the memory a window
  takes. It suits small screens and screens that change in few places.

If both are built in, choose with `App::renderer(Renderer::Software)`. On Wayland
a keyboard on the screen can type, through version 1 or 3 of the text input
protocol.

| Feature | Adds |
|---|---|
| `gpu`, `software` | The renderers; `software` is off by default |
| `wayland`, `x11` | The window systems to support on Linux |
| `window-frame` | A title bar where a Wayland compositor draws none |
| `clipboard` | Copying and pasting between applications |
| `accessibility` | Support for screen readers, through AccessKit; off by default |
| `jpeg`, `svg`, `webp` | Image formats besides PNG |
| `testing` | `TestWindow`, which runs a view without a window or a GPU |

## Benchmarks

Lower is better in every row. The best number is bold, and the last column says
who is better and by how much, against the closest of the others. "Even" means
that the difference is too small to count.

Of the 29 rows Ruthless is better in 27. The list on the GPU is even, and Skia is
better at drawing the whole screen on the GPU.

The same screens in Ruthless and in Slint 1.19.1, each redrawn 60 times a second,
measured in December 2026. CPU per update is all CPU time of the program divided
by the number of updates. Medians of 10 runs.

No board has been measured yet, and one will give other numbers. The programs
are not part of this repository, so take the numbers as a report, not as
something you can repeat from here.

Linux on Wayland (Weston without a display), drawn by the processor, on a virtual
machine with two cores of an EPYC 7763:

| | Ruthless | Slint | Better |
|---|---:|---:|---|
| CPU per update, a changing number | **92 µs** | 162 µs | Ruthless, 1.8x |
| CPU per update, a moving gauge | **255 µs** | 1173 µs | Ruthless, 4.6x |
| CPU per update, a scrolling list of 1,000 rows | **215 µs** | 452 µs | Ruthless, 2.1x |
| CPU per update, the whole screen | **462 µs** | 646 µs | Ruthless, 1.4x |
| Peak memory, the list | **15 MB** | 25 MB | Ruthless, 1.7x |
| Program size | **4.6 MB** | 16.5 MB | Ruthless, 3.6x |
| Crates | **89** | 315 | Ruthless, 3.5x |
| Clean build | **128 s** | 391 s | Ruthless, 3.1x |

Windows 11 on a laptop with a Ryzen 9 8945HS and its Radeon 780M, drawn by the
processor:

| | Ruthless | Slint | Better |
|---|---:|---:|---|
| CPU per update, a changing number | **285 µs** | 463 µs | Ruthless, 1.6x |
| CPU per update, a moving gauge | **382 µs** | 2806 µs | Ruthless, 7.3x |
| CPU per update, a scrolling list of 1,000 rows | **499 µs** | 879 µs | Ruthless, 1.8x |
| CPU per update, the whole screen | **750 µs** | 1246 µs | Ruthless, 1.7x |
| Peak memory, the list | **13 MB** | 15 MB | Ruthless, 1.2x |
| Program size | **3.4 MB** | 12.9 MB | Ruthless, 3.8x |
| Crates | **57** | 238 | Ruthless, 4.2x |
| Clean build | **43 s** | 97 s | Ruthless, 2.3x |

The same laptop, drawn by the GPU, in January 2027. Ruthless uses Direct3D 11
there, and Slint was built with its OpenGL renderers:

| | Ruthless | Slint, FemtoVG | Slint, Skia | Better |
|---|---:|---:|---:|---|
| CPU per update, a changing number | **708 µs** | 1896 µs | 1728 µs | Ruthless, 2.4x |
| CPU per update, a moving gauge | **769 µs** | 1429 µs | 1721 µs | Ruthless, 1.9x |
| CPU per update, a scrolling list | **869 µs** | 1746 µs | 1631 µs | Ruthless, 1.9x |
| CPU per update, the whole screen | **976 µs** | 2279 µs | 1696 µs | Ruthless, 1.7x |
| GPU per update, a changing number | **234 µs** | 451 µs | 411 µs | Ruthless, 1.8x |
| GPU per update, a moving gauge | **275 µs** | 355 µs | 384 µs | Ruthless, 1.3x |
| GPU per update, a scrolling list | 340 µs | 388 µs | 348 µs | Even |
| GPU per update, the whole screen | 452 µs | 462 µs | **422 µs** | Skia, 1.07x |
| Peak memory, the list | **45 MB** | 197 MB | 190 MB | Ruthless, 4.2x |
| First frame | **167 ms** | 647 ms | 479 ms | Ruthless, 2.9x |
| Program size | **3.3 MB** | 12.6 MB | 21.6 MB | Ruthless, 3.8x |
| Crates | **69** | 245 | 270 | Ruthless, 3.6x |
| Clean build | **59 s** | 105 s | 118 s | Ruthless, 1.8x |

While nothing changes, all of them use 0.4 to 0.5 % of one core on Windows and
0.2 % on Linux, measuring included. Most runs are within 10 to 50 % of each other
and a few are further off, so small differences mean little. Skia with partial
rendering measured much the same as without it.

Nearly all of the GPU time of a small change is what showing any frame takes, even
an empty one. Where most of the window changes, the time goes into filling pixels:
Ruthless and Skia are even for the list, and Skia is ahead for the whole screen.
OpenGL, which Ruthless uses on Linux, has not been measured
on a GPU there.

## Known limits

- One window per process.
- Needs a window system; it does not draw to a display directly.
- Not tried on macOS.
- Screen readers are tested through the interfaces they use, not yet with the
  readers themselves.

## Contributing

Issues and pull requests are welcome. Before you send a change:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --all-features
cargo test --workspace --all-features
```

`outline_redraws` outlines what every frame draws again, which shows a view that
is drawn too often. A change to how something is drawn comes with a test that fails without it.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. What you
contribute is licensed the same way, without further terms.
