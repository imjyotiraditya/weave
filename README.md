# Whiplash

[![CI](https://github.com/imjyotiraditya/whiplash/actions/workflows/ci.yml/badge.svg)](https://github.com/imjyotiraditya/whiplash/actions/workflows/ci.yml)

A small declarative GUI toolkit for Rust, for desktops and embedded Linux.

The interface is built once, as a tree of views. When a value changes, only the
properties that read it are updated, and only the pixels that differ are drawn
again. While nothing changes, nothing runs.

<p>
  <img src="tests/pictures/light.png" width="320" alt="Buttons, switches, a slider and a card in the light theme">
  <img src="tests/pictures/dark.png" width="320" alt="The same widgets in the dark theme">
</p>

- Views are written in Rust with `view!`, and checked by the compiler.
- Draws with OpenGL, or with the processor alone on a device without a GPU.
- Runs on Windows, and on Linux with Wayland or X11.
- Widgets for forms, menus, dialogs and long lists, in a light and a dark theme.
- Keyboard, touch, input methods, screen readers and right-to-left languages.
- Views can be tested without a window.

Whiplash is young. The interface of the crate may still change between versions, and
the [known limits](#known-limits) say what is missing.

## Getting started

Whiplash is not on crates.io yet:

```toml
[dependencies]
whiplash = { git = "https://github.com/imjyotiraditya/whiplash" }
```

It needs Rust 1.95 or later. A window with a counter:

```rust
use whiplash::prelude::*;

fn main() -> Result<(), whiplash::Error> {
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

Whiplash bundles no fonts, so register the ones your theme uses.

The examples show more:

```sh
cargo run --release --example gallery     # the widgets
cargo run --release --example languages   # changes its language while it runs
cargo run --release --example remote      # values from another thread
```

They load Noto Sans from `/usr/share/fonts/truetype/noto`. Elsewhere, set
`WHIPLASH_FONT_DIR` to a directory with `NotoSans-Regular.ttf` and
`NotoSans-Bold.ttf`.

`cargo doc --open --all-features` builds the documentation, which describes every
public item and the whole syntax of `view!`.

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
use whiplash::prelude::*;
use whiplash::testing::TestWindow;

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
whiplash = { git = "https://github.com/imjyotiraditya/whiplash", default-features = false, features = ["software", "wayland"] }
```

- **OpenGL** needs version 2.1, or OpenGL ES 2.0, or later. It suits screens
  where large areas move.
- **Software** loads no graphics driver, which saves most of the memory a window
  takes. It suits small screens and screens that change in few places.

If both are built in, choose with `App::renderer(Renderer::Software)`. On Wayland
a keyboard on the screen can type, through version 1 or 3 of the text input
protocol.

| Feature | Adds |
|---|---|
| `opengl`, `software` | The renderers; `software` is off by default |
| `wayland`, `x11` | The window systems to support on Linux |
| `window-frame` | A title bar where a Wayland compositor draws none |
| `clipboard` | Copying and pasting between applications |
| `accessibility` | Support for screen readers, through AccessKit; off by default |
| `jpeg`, `svg`, `webp` | Image formats besides PNG |
| `testing` | `TestWindow`, which runs a view without a window or a GPU |

## Benchmarks

The same screens in whiplash and in Slint 1.19.1, each redrawn 60 times a second,
measured in December 2026. CPU per update is all CPU time of the program divided
by the number of updates. Medians of 10 runs. The best number of each row is
bold where the difference means something.

No board has been measured yet, and one will give other numbers. The programs
are not part of this repository, so take the numbers as a report, not as
something you can repeat from here.

Linux on Wayland (Weston without a display), drawn by the processor, on a virtual
machine with two cores of an EPYC 7763:

| | whiplash | Slint |
|---|---|---|
| CPU per update, a changing number | **92 µs** | 162 µs |
| CPU per update, a moving gauge | **255 µs** | 1173 µs |
| CPU per update, a scrolling list of 1,000 rows | **215 µs** | 452 µs |
| CPU per update, the whole screen | **462 µs** | 646 µs |
| Peak memory, the list | **15 MB** | 25 MB |
| Program size | **4.6 MB** | 16.5 MB |
| Crates | **89** | 315 |
| Clean build | **128 s** | 391 s |

Windows 11 on a laptop with a Ryzen 9 8945HS and its Radeon 780M, drawn by the
processor:

| | whiplash | Slint |
|---|---|---|
| CPU per update, a changing number | **285 µs** | 463 µs |
| CPU per update, a moving gauge | **382 µs** | 2806 µs |
| CPU per update, a scrolling list of 1,000 rows | **499 µs** | 879 µs |
| CPU per update, the whole screen | **750 µs** | 1246 µs |
| Peak memory, the list | **13 MB** | 15 MB |
| Program size | **3.4 MB** | 12.9 MB |
| Crates | **57** | 238 |
| Clean build | **43 s** | 97 s |

The same laptop, with OpenGL:

| | whiplash | Slint, FemtoVG | Slint, Skia |
|---|---|---|---|
| CPU per update, a changing number | **738 µs** | 1528 µs | 1420 µs |
| CPU per update, a moving gauge | **850 µs** | 1065 µs | 1368 µs |
| CPU per update, a scrolling list | **799 µs** | 1333 µs | 1257 µs |
| CPU per update, the whole screen | **911 µs** | 1693 µs | 1394 µs |
| GPU per update, a changing number | **355 µs** | 377 µs | 362 µs |
| GPU per update, a moving gauge | 392 µs | **314 µs** | 337 µs |
| GPU per update, a scrolling list | **304 µs** | 340 µs | 315 µs |
| GPU per update, the whole screen | 381 µs | 375 µs | 378 µs |
| Peak memory, the list | 191 MB | 170 MB | **166 MB** |
| First frame | **415 ms** | 645 ms | 478 ms |
| Program size | **3.4 MB** | 12.6 MB | 21.6 MB |
| Crates | **62** | 245 | 270 |
| Clean build | **48 s** | 101 s | 118 s |

While nothing changes, all of them use 0.4 to 0.5 % of one core on Windows and
0.2 % on Linux, measuring included. Most runs are within 10 to 50 % of each other
and a few are further off, so small differences mean little. Skia with partial
rendering measured much the same as without it.

Most of the memory with OpenGL is the driver's. Part of whiplash's GPU time is a
copy of the window that it needs where the system does not tell the age of the
back buffer, as here.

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

A change to how something is drawn comes with a test that fails without it.

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. What you
contribute is licensed the same way, without further terms.
