use alacritty_terminal::{
    event::EventListener,
    grid::Dimensions,
    index::Point,
    term::{Term, cell::Cell, cell::Flags, color::Colors, search::Match},
    vte::ansi::CursorShape,
};
use gpui::Hsla;

use super::{
    boxes,
    ink::{DIM, Ink},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

/// How a run of cells paints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub fg: Hsla,
    /// None where the terminal's ground shows.
    pub bg: Option<Hsla>,
    pub bold: bool,
    pub italic: bool,
    pub underline: Underline,
    pub underline_color: Hsla,
    pub strike: bool,
}

/// One screen line: a char per cell, and style runs over its bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub text: String,
    pub runs: Vec<(usize, Style)>,
    /// Cells painted on their own at their column: combining clusters and drawn characters.
    pub alone: Vec<(usize, String, Style)>,
    /// Its ground stays inside its cells, as Ghostty's `neverExtendBg` says.
    pub keeps: bool,
}

/// The cursor where it shows: its cell, shape, and what the cell holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Cursor {
    pub row: usize,
    pub column: usize,
    pub shape: CursorShape,
    pub wide: bool,
    pub text: String,
    pub style: Style,
}

/// A terminal's screen as it paints.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub rows: Vec<Row>,
    pub cursor: Option<Cursor>,
    /// The cursor's row and column while on screen, shown or hidden.
    pub caret: Option<(usize, usize)>,
}

impl Frame {
    /// The screen's text, trailing spaces gone.
    pub fn text(&self) -> String {
        let lines: Vec<String> = self
            .rows
            .iter()
            .map(|row| {
                let mut cells: Vec<String> = row.text.chars().map(String::from).collect();
                for (column, text, _) in &row.alone {
                    cells[*column] = text.clone();
                }
                cells.concat().trim_end().to_string()
            })
            .collect();
        lines.join("\n").trim_end().to_string()
    }
}

/// The screen as it shows now, scrolled back or not; `lit` matches wear their washes.
pub fn frame<T: EventListener>(
    term: &Term<T>,
    ink: &Ink,
    lit: &[(Match, Hsla)],
    link: Option<&Match>,
) -> Frame {
    let content = term.renderable_content();
    let offset = content.display_offset as i32;
    let mut rows = vec![Row::default(); term.screen_lines()];
    let at = content.cursor.point;
    let mut cursor = None;
    for indexed in content.display_iter {
        let (point, cell) = (indexed.point, indexed.cell);
        let row = (point.line.0 + offset) as usize;
        let mut look = style(cell, ink, content.colors);
        rows[row].keeps |=
            look.bg.is_none() || super::prompts::part(cell).is_some() || powerline(cell.c);
        let covers = |contains: &dyn Fn(Point) -> bool| {
            let (line, column) = (point.line, point.column);
            contains(point)
                || (cell.flags.contains(Flags::WIDE_CHAR) && contains(Point::new(line, column + 1)))
                || (cell.flags.contains(Flags::WIDE_CHAR_SPACER)
                    && contains(Point::new(line, column - 1)))
        };
        if content
            .selection
            .as_ref()
            .is_some_and(|range| covers(&|at| range.contains(at)))
        {
            look.bg = Some(ink.selection);
            look.fg = ink.selection_text.unwrap_or(look.fg);
        } else if let Some((_, wash)) = lit.iter().find(|(hit, _)| covers(&|at| hit.contains(&at)))
        {
            look.bg = Some(*wash);
        }
        let spacer = cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);
        // A placeholder's image draws over its cell; its glyph never.
        let hidden = cell.flags.contains(Flags::HIDDEN) || cell.c == super::graphics::PLACEHOLDER;
        if !hidden
            && look.underline == Underline::None
            && link.is_some_and(|link| covers(&|at| link.contains(&at)))
        {
            look.underline = Underline::Single;
            look.underline_color = look.fg;
        }
        let marks = cell.zerowidth().filter(|marks| !marks.is_empty());
        let alone = (!hidden && (marks.is_some() || boxes::drawn(cell.c))).then(|| {
            std::iter::once(cell.c)
                .chain(marks.into_iter().flatten().copied())
                .collect::<String>()
        });
        let shown = if spacer || hidden || alone.is_some() {
            ' '
        } else {
            cell.c
        };
        push(&mut rows[row], shown, look);
        if point == at && content.cursor.shape != CursorShape::Hidden {
            cursor = Some(Cursor {
                row,
                column: point.column.0,
                shape: content.cursor.shape,
                wide: cell.flags.contains(Flags::WIDE_CHAR),
                text: alone.clone().unwrap_or_else(|| shown.to_string()),
                style: look,
            });
        }
        if let Some(alone) = alone {
            rows[row].alone.push((point.column.0, alone, look));
        }
    }
    let row = at.line.0 + offset;
    let caret = (0..rows.len() as i32)
        .contains(&row)
        .then_some((row as usize, at.column.0));
    Frame {
        rows,
        cursor,
        caret,
    }
}

/// Ghostty's powerline glyphs, whose rows keep their ground.
fn powerline(c: char) -> bool {
    matches!(c, '\u{E0B0}'..='\u{E0C8}' | '\u{E0CA}' | '\u{E0CC}'..='\u{E0D2}' | '\u{E0D4}')
}

fn push(row: &mut Row, shown: char, style: Style) {
    let len = shown.len_utf8();
    row.text.push(shown);
    match row.runs.last_mut() {
        Some((bytes, last)) if *last == style => *bytes += len,
        _ => row.runs.push((len, style)),
    }
}

fn style(cell: &Cell, ink: &Ink, set: &Colors) -> Style {
    let flags = cell.flags;
    let (mut fg, mut bg) = (ink.resolve(cell.fg, set), ink.resolve(cell.bg, set));
    if flags.contains(Flags::INVERSE) {
        std::mem::swap(&mut fg, &mut bg);
    }
    if flags.contains(Flags::DIM) {
        fg = fg.opacity(DIM);
    }
    let hidden = flags.contains(Flags::HIDDEN);
    if hidden {
        fg = bg;
    }
    let underline = if hidden {
        Underline::None
    } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
        Underline::Double
    } else if flags.contains(Flags::UNDERCURL) {
        Underline::Curly
    } else if flags.contains(Flags::DOTTED_UNDERLINE) {
        Underline::Dotted
    } else if flags.contains(Flags::DASHED_UNDERLINE) {
        Underline::Dashed
    } else if flags.contains(Flags::UNDERLINE) {
        Underline::Single
    } else {
        Underline::None
    };
    Style {
        fg,
        bg: (bg != ink.bg).then_some(bg),
        bold: flags.contains(Flags::BOLD),
        italic: flags.contains(Flags::ITALIC),
        underline,
        underline_color: cell
            .underline_color()
            .map_or(fg, |color| ink.resolve(color, set)),
        strike: flags.contains(Flags::STRIKEOUT) && !hidden,
    }
}
