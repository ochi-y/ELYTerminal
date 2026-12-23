//! Reset input modes: what a program that died left on, the screen and history kept.

use alacritty_terminal::term::TermMode;
use gpui::Context;

use super::{mouse::MouseMode, tap::QUIET, view::TerminalView};

/// The modes a reset turns off that `mode` and `mouse` hold, by name.
fn on(mouse: MouseMode, mode: TermMode) -> Vec<&'static str> {
    [
        (mouse != MouseMode::default(), "mouse tracking"),
        (
            !cfg!(windows) && mode.contains(TermMode::FOCUS_IN_OUT),
            "focus reporting",
        ),
        (
            mode.intersects(TermMode::KITTY_KEYBOARD_PROTOCOL),
            "kitty keyboard flags",
        ),
        (!mode.contains(TermMode::SHOW_CURSOR), "a hidden cursor"),
    ]
    .into_iter()
    .filter_map(|(on, what)| on.then_some(what))
    .collect()
}

impl TerminalView {
    /// Asks the tap's next read in ground to turn off mouse tracking, focus reporting and the kitty flags, and to show the cursor.
    pub(super) fn reset_modes(&mut self, cx: &mut Context<Self>) {
        let (pid, wake) = (self.pty.pid, self.pty.wake.clone());
        let on = on(self.mouse, *self.pty.term.lock().mode());
        match on.is_empty() {
            true => log::info!("terminal {pid}: input modes reset asked; nothing on"),
            false => log::info!(
                "terminal {pid}: input modes reset asked; on: {}",
                on.join(", ")
            ),
        }
        wake.ask(pid);
        // A program gone silent inside a sequence is cancelled.
        cx.spawn(async move |view, cx| {
            while wake.pending() && view.upgrade().is_some() {
                cx.background_executor().timer(QUIET).await;
                wake.ring(pid);
            }
        })
        .detach();
    }
}
