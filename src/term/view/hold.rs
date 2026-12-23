//! A pane `--noclose` keeps once its program ends: its output, then one line saying how it ended.

use std::process::ExitStatus;

use alacritty_terminal::{
    event::EventListener,
    grid::Dimensions,
    index::Line,
    term::Term,
    vte::ansi::{Attr, CharsetIndex, Handler, StandardCharset},
};
use ely_gpui_component::i18n::I18n;
use gpui::Context;

use super::TerminalView;

impl TerminalView {
    /// Keeps the pane after its program ended with `status`: the notice below the output, and nothing that reads the program.
    pub fn hold(&mut self, status: ExitStatus, cx: &mut Context<Self>) {
        let notice = notice(status, cx.global::<I18n>());
        write(&mut self.pty.term.lock(), &notice);
        self.kept = true;
        log::info!(
            "terminal {}: its program ended, {status}; held, as --noclose asked",
            self.pty.pid
        );
        cx.notify();
    }
}

/// How `status` ended, as the held pane's last line says.
fn notice(status: ExitStatus, words: &I18n) -> String {
    match (status.code(), signal(status)) {
        (Some(code), _) => words.text("et.hold.exited", &[("code", &code.to_string())]),
        (None, Some(signal)) => words.text("et.hold.signal", &[("signal", &signal.to_string())]),
        (None, None) => unreachable!("terminal: an ended program's {status} has no code"),
    }
    .to_string()
}

#[cfg(unix)]
fn signal(status: ExitStatus) -> Option<i32> {
    std::os::unix::process::ExitStatusExt::signal(&status)
}

#[cfg(windows)]
fn signal(_: ExitStatus) -> Option<i32> {
    None
}

/// `notice` on its own line below the cursor and the screen's last written row, in the default look, letters and no link.
fn write<T: EventListener>(term: &mut Term<T>, notice: &str) {
    term.terminal_attribute(Attr::Reset);
    term.set_hyperlink(None);
    term.configure_charset(CharsetIndex::G0, StandardCharset::Ascii);
    term.set_active_charset(CharsetIndex::G0);
    let cursor = term.grid().cursor.point.line.0;
    let written = (0..term.screen_lines() as i32)
        .rev()
        .find(|line| !term.grid()[Line(*line)].is_clear());
    let below = written.map_or(cursor, |line| line.max(cursor));
    // The whole screen scrolls, so a program's region neither bends nor bounds the line feed.
    term.set_scrolling_region(1, None);
    term.goto(below, 0);
    if !term.grid()[Line(below)].is_clear() {
        term.linefeed();
    }
    for character in notice.chars() {
        term.input(character);
    }
}
