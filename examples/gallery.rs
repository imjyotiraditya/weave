//! A tour of the built-in widgets.
//!
//! Run with `cargo run --example gallery`. Text needs a font: by default the
//! example loads Noto Sans from `/usr/share/fonts/truetype/noto`; point
//! `RUTHLESS_FONT_DIR` at another directory holding `NotoSans-Regular.ttf` and
//! `NotoSans-Bold.ttf` to use a different copy.

use std::path::PathBuf;

use ruthless::prelude::*;

const FAMILY: &str = "Noto Sans";
const ADD: &[u8] = include_bytes!("assets/add.png");
const REMOVE: &[u8] = include_bytes!("assets/remove.png");
const CHECK: &[u8] = include_bytes!("assets/check.png");
const MODES: [&str; 4] = ["Eco", "Comfort", "Sport", "Track"];

fn load_fonts() -> Result<(), ruthless::Error> {
    let dir = std::env::var_os("RUTHLESS_FONT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/usr/share/fonts/truetype/noto".into());
    for (file, weight) in [
        ("NotoSans-Regular.ttf", FontWeight::REGULAR),
        ("NotoSans-Bold.ttf", FontWeight::BOLD),
    ] {
        match std::fs::read(dir.join(file)) {
            Ok(data) => register_font(FAMILY, weight, data)?,
            Err(e) => eprintln!("gallery: cannot read {}: {e}", dir.join(file).display()),
        }
    }
    Ok(())
}

fn theme_for(dark: bool) -> Theme {
    let theme = if dark {
        Theme::dark()
    } else {
        Theme::default()
    };
    theme.font_family(FAMILY)
}

/// A titled card that takes an equal share of the row.
#[component]
fn Section(title: Prop<String>, children: Children) -> impl View {
    view! {
        Card(weight: 1) {
            Text(title, style: TextRole::Title)
            (children)
        }
    }
}

#[component]
fn Counter() -> impl View {
    let count = signal(0);
    let (adding, asking) = (signal(false), signal(false));
    let reset = move || {
        count.set(0);
        asking.set(false);
    };
    view! {
        Column(gap: 16) {
            Text("{count}", style: TextRole::Display)
            Row(gap: 8, align: Align::Center) {
                IconButton(
                    REMOVE,
                    description: "Remove one",
                    tooltip: "Remove one",
                    enabled: move || count.get() > 0,
                    on_click: move || count.update(|c| *c -= 1),
                )
                IconButton(
                    ADD,
                    description: "Add one",
                    tooltip: "Add one",
                    on_click: move || count.update(|c| *c += 1),
                )
            }
            Row(gap: 8) {
                Stack {
                    Button("Add more", on_click: move || adding.set(true))
                    if adding.get() {
                        Menu(on_close: move || adding.set(false)) {
                            for n in [5, 10, 50] {
                                MenuItem("Add {n}", on_click: move || count.update(|c| *c += n))
                            }
                        }
                    }
                }
                Button(
                    "Reset",
                    kind: ButtonKind::Secondary,
                    enabled: move || count.get() != 0,
                    on_click: move || asking.set(true),
                )
            }
            Progress(move || count.get() as f32 / 100.0, description: "Count")
            if asking.get() {
                Dialog(on_close: move || asking.set(false)) {
                    Text("Start again from zero?", style: TextRole::Title)
                    Row(gap: 8) {
                        Button("Reset", on_click: reset)
                        Button(
                            "Keep {count}",
                            kind: ButtonKind::Secondary,
                            on_click: move || asking.set(false),
                        )
                    }
                }
            }
        }
    }
}

#[component]
fn Controls() -> impl View {
    let level = signal(0.4_f32);
    let mode = signal(1_usize);
    let assist = signal(true);
    view! {
        Column(gap: 24) {
            Row(gap: 12, align: Align::Center) {
                Text("Level", weight: 1)
                Text(
                    "{level.get() * 100.0:.0}%",
                    style: TextRole::Label,
                    color: || theme().colors.text_muted,
                )
            }
            Slider(level, description: "Level")
            Scroll(layout: Layout::Row, gap: 8, width: Length::Fill) {
                for (i, name) in MODES.into_iter().enumerate() {
                    Chip(name, selected: move || mode.get() == i, on_click: move || mode.set(i))
                }
            }
            Row(gap: 12, align: Align::Center) {
                Text("Assist", weight: 1)
                Switch(assist, description: "Assist")
            }
            if assist.get() {
                Row(gap: 8, align: Align::Center) {
                    Icon(CHECK, icon_size: 18)
                    Text("Assist tuned for {MODES[mode.get()]}")
                }
            } else {
                Text("Assist is off")
            }
        }
    }
}

#[component]
fn Items() -> impl View {
    let items = signal(Vec::from_iter((1..=12).map(|n| format!("Item {n}"))));
    let name = signal(String::new());
    let add = move || {
        if !name.get_untracked().is_empty() {
            items.update(|items| items.insert(0, name.get_untracked()));
            name.set(String::new());
        }
    };
    view! {
        Column(gap: 16, weight: 1) {
            Scroll(weight: 1, width: Length::Fill) {
                for item in items.get() {
                    Column(width: Length::Fill) {
                        Text(item, padding_vertical: 12)
                        Divider()
                    }
                }
            }
            Row(gap: 8) {
                TextInput(name, placeholder: "New item", description: "New item", weight: 1, on_submit: add)
                Button(
                    "Add",
                    kind: ButtonKind::Secondary,
                    enabled: move || !name.with(String::is_empty),
                    on_click: add,
                )
            }
        }
    }
}

fn main() -> Result<(), ruthless::Error> {
    load_fonts()?;
    set_theme(theme_for(false));

    App::new("Ruthless gallery").size(1024.0, 600.0).run(|| {
        let dark = signal(false);
        effect(move || set_theme(theme_for(dark.get())));
        view! {
            Column(size: Length::Fill, padding: 24, gap: 24) {
                Row(align: Align::Center, gap: 12) {
                    Text("Ruthless", style: TextRole::Headline, weight: 1)
                    Text("Dark theme", color: || theme().colors.text_muted)
                    Switch(dark, description: "Dark theme")
                }
                Row(gap: 24, weight: 1, align: Align::Stretch) {
                    Section(title: "Counter") { Counter() }
                    Section(title: "Controls") { Controls() }
                    Section(title: "List") { Items() }
                }
            }
        }
    })
}
