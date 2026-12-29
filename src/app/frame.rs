//! Bringing the tree up to date before it is drawn.

use crate::app::input::Input;
use crate::geometry::Size;
use crate::reactive::sender;
use crate::reactive::ticker::run_tickers;
use crate::theme::Theme;
use crate::tree::layout::layout;
use crate::tree::{report_scrolling, with_tree};

/// Brings the tree to the next frame, `dt` seconds after the last one. Returns
/// whether something goes on moving.
pub(crate) fn advance(input: &mut Input, dt: f32, viewport: Size, theme: &Theme) -> bool {
    sender::apply_sent();
    let ticking = run_tickers(dt);
    let flinging = input.step_flings(dt);
    let animating = with_tree(|t| t.animate(dt));
    settle(viewport, theme);
    ticking || flinging || animating
}

/// Lays out what changed. Lists that scrolled or changed size build new rows,
/// which need a layout of their own.
fn settle(viewport: Size, theme: &Theme) {
    for _ in 0..3 {
        report_scrolling();
        let settled = with_tree(|t| {
            if t.needs_layout {
                layout(t, viewport, theme);
            }
            t.scrolled.is_empty()
        });
        if settled {
            return;
        }
    }
}
