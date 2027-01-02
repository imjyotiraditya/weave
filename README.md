<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo-light.svg" width="420" alt="Ruthless">
  </picture>
</p>

<p align="center">
  A small declarative GUI toolkit for Rust, for desktops and embedded Linux.
</p>

<p align="center">
  <a href="https://github.com/imjyotiraditya/ruthless/actions/workflows/ci.yml"><img src="https://github.com/imjyotiraditya/ruthless/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="#getting-started">Getting started</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#writing-views">Writing views</a> ·
  <a href="#embedded-linux">Embedded Linux</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#known-limits">Known limits</a>
</p>

Ruthless builds an interface once, as a tree of views. When a value changes, it
updates only the properties that read that value and draws only the part of the
window that differs. While nothing changes, nothing runs.

- **Checked by the compiler.** Views are written in Rust, with the `view!` macro.
- **Cross-platform.** Windows, Linux with Wayland or X11, and the browser.
- **Works without a GPU.** A device can draw with its processor alone.
- **Ready-made widgets.** Forms, menus, dialogs and long lists, in a light and a
  dark theme.
- **Accessible and international.** Keyboard, touch, input methods, screen
  readers and languages written from right to left.
- **Testable.** A view can be tested without a window.

Ruthless is young. Its interface may still change between versions, and the
[known limits](#known-limits) say what is missing.

## Getting started

Ruthless needs Rust 1.95 or later. It is not on crates.io yet, so add it from this
repository:

```toml
[dependencies]
ruthless = { git = "https://github.com/imjyotiraditya/ruthless" }
```

A window with a counter:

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

| Command | Shows |
|---|---|
| `cargo run --release --example gallery` | The widgets |
| `cargo run --release --example languages` | Changing the language while it runs |
| `cargo run --release --example remote` | Values from another thread |

They load Noto Sans from `/usr/share/fonts/truetype/noto`. Elsewhere, set
`RUTHLESS_FONT_DIR` to a directory with `NotoSans-Regular.ttf` and
`NotoSans-Bold.ttf`.

`cargo doc --open -p ruthless` builds the documentation, which describes every
public item and the whole syntax of `view!`.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/how-dark.svg">
  <img src="assets/how-light.svg" alt="A signal changes, only the views that read it update, and only the area they changed is drawn again">
</picture>

This is the component from the [next section](#writing-views), after the
temperature went from 21.4 to 21.5 degrees. Ruthless can outline what each frame
draws again, and did so here. The rest of the window was not touched:

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/redraw-dark.png">
    <img src="assets/redraw-light.png" width="400" alt="A heating control with a red outline around the last digit, the unit and the slider's handle">
  </picture>
</p>

Call `outline_redraws` to see the same in your own program. It finds views that
are drawn more often than they need to be.

A frame passes through four layers:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/arch-dark.svg">
  <img src="assets/arch-light.svg" alt="Your program feeds the tree, the tree is recorded as a scene, and a renderer draws it with Direct3D 11, OpenGL, WebGL 2 or the processor">
</picture>

## Writing views

A view has its properties in parentheses, by name, and its children in braces.
`if`, `match` and `for` work as in Rust, and follow the signals they read:

```rust
#[component]
fn Heating(on: Signal<bool>, target: Signal<f32>) -> impl View {
    view! {
        Card(gap: 16, padding: 24) {
            Row(align: Align::Center) {
                Text("Heating", style: TextRole::Title, weight: 1)
                Switch(on, description: "Heating")
            }
            if on.get() {
                Text("{16.0 + target.get() * 12.0:.1} °C", style: TextRole::Display)
                Slider(target, description: "Target")
            } else {
                Text("Off")
            }
        }
    }
}
```

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/heating-dark.png">
    <img src="assets/heating-light.png" width="400" alt="The component: a card with a title, a switch, a temperature and a slider">
  </picture>
</p>

A component is used like any other view, as `Heating(on: on, target: level)`, and
also takes the properties that all views share, such as `padding`.

A property takes a value, a `Signal` or a closure, and the last two keep it up
to date. Other threads write to a signal through its `sender()`.

| Kind | Names |
|---|---|
| Layout | `Row`, `Column`, `Stack`, `Scroll`, `List`, `Spacer` |
| Content | `Text`, `Image`, `Icon`, `Canvas` |
| Controls | `Button`, `IconButton`, `Switch`, `Checkbox`, `Slider`, `Segmented`, `Select`, `Chip`, `TextInput` |
| Surfaces | `Card`, `Dialog`, `Menu`, `Divider`, `Progress` |
| Time | `ticker`, `transition`, `timer`, `Signal::stale_after` |

All widgets work with the keyboard: Tab moves the focus. `enabled`, `focus`,
`on_key` and `tooltip` are properties of every view. `Theme::right_to_left`
mirrors the interface for languages written that way.

With the feature `accessibility`, screen readers can read and use the interface;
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
[dependencies.ruthless]
git = "https://github.com/imjyotiraditya/ruthless"
default-features = false
features = ["software", "wayland"]
```

| Renderer | Needs | Suits |
|---|---|---|
| `gpu` | OpenGL 2.1, OpenGL ES 2.0, or later | Screens where large areas move |
| `software` | No graphics driver, which saves most of the memory a window takes | Small screens, and screens that change in few places |

If both are built in, choose with `App::renderer(Renderer::Software)`. On Wayland
a keyboard on the screen can type, through version 1 or 3 of the text input
protocol.

### Features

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

The same screens in Ruthless and in Slint 1.19.1, each redrawn 60 times a second.
Of the 29 measurements Ruthless is better in 27. The scrolling list on the GPU is
even, and Skia is better at drawing the whole screen on the GPU.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/cpu-dark.svg">
  <img src="assets/cpu-light.svg" alt="CPU time per update on Linux, drawn by the processor. Ruthless and Slint: a changing number 92 and 162 microseconds, a moving gauge 255 and 1173, a scrolling list 215 and 452, the whole screen 462 and 646">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/gpu-dark.svg">
  <img src="assets/gpu-light.svg" alt="GPU time per update on a Windows laptop. Ruthless, Slint with FemtoVG and Slint with Skia: a changing number 234, 451 and 411 microseconds, a moving gauge 275, 355 and 384, a scrolling list 340, 388 and 348, the whole screen 452, 462 and 422">
</picture>

No board has been measured yet, and one will give other numbers. The programs
are not part of this repository, so take the numbers as a report, not as
something you can repeat from here.

In the tables the best number is bold. The last column compares Ruthless with the
closest of the others, and "Even" means that the difference is too small to count.

<details>
<summary><b>Linux, drawn by the processor</b></summary>

Wayland (Weston without a display), on a virtual machine with two cores of an
EPYC 7763, in December 2026.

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

</details>

<details>
<summary><b>Windows, drawn by the processor</b></summary>

Windows 11 on a laptop with a Ryzen 9 8945HS and its Radeon 780M, in December
2026.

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

</details>

<details>
<summary><b>Windows, drawn by the GPU</b></summary>

The same laptop, in January 2027. Ruthless uses Direct3D 11 there, and Slint was
built with its OpenGL renderers.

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

Nearly all of the GPU time of a small change is what showing any frame takes, even
an empty one. Where most of the window changes, the time goes into filling pixels.

</details>

<details>
<summary><b>How it was measured</b></summary>

CPU per update is all CPU time of the program divided by the number of updates.
The numbers are medians of 10 runs. Most runs are within 10 to 50 % of each other
and a few are further off, so small differences mean little.

While nothing changes, all of the programs use 0.4 to 0.5 % of one core on Windows
and 0.2 % on Linux, measuring included. Skia with partial rendering measured much
the same as without it. OpenGL, which Ruthless uses on Linux, has not been
measured on a GPU there.

</details>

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
