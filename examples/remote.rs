//! Updating the interface from a background thread.
//!
//! A worker thread stands in for a data source such as a sensor or a network
//! feed. It writes to signals through `SignalSender`s; each write repaints
//! only the text that shows it. Run with `WHIPLASH_DEBUG_DAMAGE=1` to see the
//! repainted regions.

use std::thread;
use std::time::Duration;

use whiplash::prelude::*;

fn main() -> Result<(), whiplash::Error> {
    let dir = std::env::var("WHIPLASH_FONT_DIR")
        .unwrap_or_else(|_| "/usr/share/fonts/truetype/noto".into());
    if let Ok(data) = std::fs::read(format!("{dir}/NotoSans-Regular.ttf")) {
        register_font("Noto Sans", FontWeight::REGULAR, data)?;
    }
    set_theme(Theme::default().font_family("Noto Sans"));

    App::new("Remote updates").size(480.0, 240.0).run(|| {
        let speed = signal(0_u32);
        let online = signal(false);
        let (speed_tx, online_tx) = (speed.sender(), online.sender());
        thread::spawn(move || {
            for tick in 0..u32::MAX {
                speed_tx.send(tick % 120);
                online_tx.send(tick % 10 < 7);
                thread::sleep(Duration::from_millis(100));
            }
        });
        view! {
            Column(padding: 24, gap: 12) {
                Text("{speed} km/h", style: TextRole::Display)
                if online.get() {
                    Text("Online")
                } else {
                    Text("Offline")
                }
                Text("This line is painted once.", style: TextRole::Label)
            }
        }
    })
}
