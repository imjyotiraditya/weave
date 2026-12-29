//! An interface in three languages, one of them written from right to left.
//!
//! The words of a language are a struct, so a missing translation does not
//! compile. Every text that reads the chosen language follows it.
//!
//! Run with `cargo run --example languages`, or `-- ar` to start in Arabic. It
//! loads Noto Sans as the gallery does, and its Devanagari and Arabic faces.

use std::path::PathBuf;

use whiplash::prelude::*;

struct Words {
    code: &'static str,
    /// The language in itself.
    name: &'static str,
    right_to_left: bool,
    language: &'static str,
    trips: fn(u32) -> String,
    add: &'static str,
    clear: &'static str,
    question: &'static str,
    keep: &'static str,
}

static LANGUAGES: [Words; 3] = [
    Words {
        code: "en",
        name: "English",
        right_to_left: false,
        language: "Language",
        trips: |n| match n {
            1 => "1 trip".into(),
            _ => format!("{n} trips"),
        },
        add: "Add a trip",
        clear: "Clear",
        question: "Clear all trips?",
        keep: "Keep",
    },
    Words {
        code: "hi",
        name: "हिन्दी",
        right_to_left: false,
        language: "भाषा",
        trips: |n| match n {
            0 | 1 => format!("{n} यात्रा"),
            _ => format!("{n} यात्राएँ"),
        },
        add: "यात्रा जोड़ें",
        clear: "मिटाएँ",
        question: "सभी यात्राएँ मिटाएँ?",
        keep: "रहने दें",
    },
    Words {
        code: "ar",
        name: "العربية",
        right_to_left: true,
        language: "اللغة",
        trips: |n| match (n, n % 100) {
            (0, _) => "لا رحلات".into(),
            (1, _) => "رحلة واحدة".into(),
            (2, _) => "رحلتان".into(),
            (_, 3..=10) => format!("{n} رحلات"),
            _ => format!("{n} رحلة"),
        },
        add: "إضافة رحلة",
        clear: "مسح",
        question: "مسح كل الرحلات؟",
        keep: "إبقاء",
    },
];

fn load_fonts() -> Result<(), whiplash::Error> {
    let dir = std::env::var_os("WHIPLASH_FONT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/usr/share/fonts/truetype/noto".into());
    // Letters that the first face lacks are taken from the others.
    for file in ["NotoSans", "NotoSansDevanagari", "NotoSansArabic"] {
        let path = dir.join(format!("{file}-Regular.ttf"));
        match std::fs::read(&path) {
            Ok(data) => register_font(file, FontWeight::REGULAR, data)?,
            Err(e) => eprintln!("languages: cannot read {}: {e}", path.display()),
        }
    }
    Ok(())
}

#[component]
fn Trips(words: Signal<&'static Words>) -> impl View {
    let trips = signal(3);
    let asking = signal(false);
    let clear = move || {
        trips.set(0);
        asking.set(false);
    };
    view! {
        Column(gap: 16) {
            Text("{(words.get().trips)(trips.get())}", style: TextRole::Headline)
            Row(gap: 8) {
                Button("{words.get().add}", on_click: move || trips.update(|n| *n += 1))
                Button(
                    "{words.get().clear}",
                    kind: ButtonKind::Secondary,
                    enabled: move || trips.get() > 0,
                    on_click: move || asking.set(true),
                )
            }
        }
        if asking.get() {
            Dialog(on_close: move || asking.set(false)) {
                Text("{words.get().question}", style: TextRole::Title)
                Row(gap: 8) {
                    Button("{words.get().clear}", on_click: clear)
                    Button(
                        "{words.get().keep}",
                        kind: ButtonKind::Secondary,
                        on_click: move || asking.set(false),
                    )
                }
            }
        }
    }
}

fn main() -> Result<(), whiplash::Error> {
    load_fonts()?;
    let wanted = std::env::args().nth(1).unwrap_or_default();
    let first = LANGUAGES.iter().position(|words| words.code == wanted);

    App::new("Languages").size(420.0, 320.0).run(move || {
        let chosen = signal(first.unwrap_or(0));
        let words = signal(&LANGUAGES[chosen.get_untracked()]);
        effect(move || {
            let now = &LANGUAGES[chosen.get()];
            words.set(now);
            let theme = Theme::default().font_family("NotoSans");
            set_theme(theme.right_to_left(now.right_to_left));
        });
        let names = LANGUAGES.iter().map(|words| words.name).enumerate();
        view! {
            Column(size: Length::Fill, padding: 24, gap: 24) {
                Trips(words: words)
                Spacer()
                Text("{words.get().language}", color: || theme().colors.text_muted)
                Select(chosen, options: names)
            }
        }
    })
}
