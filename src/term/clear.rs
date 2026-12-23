//! Clear: the history goes, and the rows above the prompt, on Windows above the cursor as ConPTY keeps.

use alacritty_terminal::{
    event::EventListener,
    grid::{Dimensions, Row, Scroll},
    index::{Column, Line},
    term::{Term, TermMode, cell::Cell},
    vte::ansi::{ClearMode, Handler},
};
use std::ops::Range;

use gpui::Context;

use super::{click::Shell, graphics::PLACEHOLDER, prompts, view::TerminalView};

/// Drops the history and the screen's rows but `kept`, moved to the top, their images too; the lines dropped above them, none on the alternate screen.
pub(super) fn clear<T: EventListener>(term: &mut Term<T>, kept: Range<usize>) -> Option<usize> {
    if term.mode().contains(TermMode::ALT_SCREEN) {
        return None;
    }
    let top = kept.start;
    let dropped = term.history_size() + top;
    // A program's scroll region would bend a scroll, so the kept rows are carried.
    let kept: Vec<Row<Cell>> = kept
        .map(|line| imageless(term.grid()[Line(line as i32)].clone()))
        .collect();
    term.clear_screen(ClearMode::All);
    term.clear_screen(ClearMode::Saved);
    let grid = term.grid_mut();
    for (line, row) in kept.into_iter().enumerate() {
        grid[Line(line as i32)] = row;
    }
    grid.cursor.point.line -= top;
    term.scroll_display(Scroll::Bottom);
    Some(dropped)
}

/// `row` with its image placeholders blank, as ED 2 would leave them.
fn imageless(mut row: Row<Cell>) -> Row<Cell> {
    for column in 0..row.len() {
        if row[Column(column)].c == PLACEHOLDER {
            row[Column(column)] = Cell::default();
        }
    }
    row
}

/// The screen rows Clear keeps: from the prompt the shell reads at, else the cursor's; ConPTY's clear keeps the cursor's row alone, and nothing when it is the first.
pub(super) fn kept<T>(term: &Term<T>, reading: bool, conpty: bool) -> Range<usize> {
    let first = top(term, reading && !conpty);
    if conpty && first > 0 {
        first..first + 1
    } else {
        first..term.screen_lines()
    }
}

/// The screen row Clear keeps first: the prompt the shell reads at, else the cursor's.
fn top<T>(term: &Term<T>, reading: bool) -> usize {
    let cursor = term.grid().cursor.point.line.0;
    let first = reading
        .then(|| prompts::start(term, cursor))
        .flatten()
        .unwrap_or(cursor);
    first.max(0) as usize
}

impl TerminalView {
    /// Clears the history and the rows above the prompt; on Windows above the cursor, ConPTY's copy too.
    pub(super) fn clear(&mut self, cx: &mut Context<Self>) {
        let mut term = self.pty.term.lock();
        let kept = kept(&term, self.shell != Shell::Busy, cfg!(windows));
        let dropped = clear(&mut term, kept);
        drop(term);
        match dropped {
            Some(lines) => {
                #[cfg(windows)]
                self.pty.clear();
                log::info!("terminal {}: cleared, {lines} lines gone", self.pty.pid);
            }
            None => log::debug!(
                "terminal {}: the alternate screen keeps no history to clear",
                self.pty.pid
            ),
        }
        if self.finder.is_some() {
            self.search(false, cx);
        }
        cx.notify();
    }
}
