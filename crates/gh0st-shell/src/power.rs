//! The last frame, [`bye`]: the panel keeps it until the power goes. The
//! dialog that asks to restart is the held confirm (`confirm.rs`).

use gh0st_ui::Canvas;
use gh0st_ui::theme::Theme;
use gh0st_ui::widgets;

/// Under the low battery card's countdown: short enough for the card.
pub const LOW_FOOT: &str = "Plug in to cancel.";

/// The screen while the system goes down: the mark, the name, and
/// restarting or shutting down. Only the side switch cuts the power, so a
/// shutdown the shell started (a flat battery) asks for it.
pub fn bye(c: &mut Canvas, t: &Theme, restart: bool, ask_switch: bool) {
    let screen = c.bounds();
    c.clear(screen, t.c.bg);
    let m = widgets::Message {
        icon: widgets::LOGO,
        tone: Some(gh0st_ui::theme::Tone::Info),
        text: "Gh0st OS",
        note: if restart {
            "Restarting\u{2026}"
        } else if ask_switch {
            "Shutting down.\nThen turn the side switch off."
        } else {
            "Shutting down\u{2026}"
        },
        keys: &[],
    };
    widgets::message(c, t, screen, &m);
}
