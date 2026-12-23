use std::ops::{Range, RangeInclusive};

use alacritty_terminal::{
    grid::Dimensions,
    index::{Boundary, Column, Line, Point},
    term::{
        Term,
        cell::{Cell, Flags},
    },
};
use ely_gpui_component::terminal::{Target, links};
use gpui::SharedString;

use super::prompts;

/// Auto-detected URLs need a complete token within both budgets.
const URL_CELLS: usize = 4096;
const URL_BYTES: usize = 16 * 1024;

/// The OSC 8 target at `point`, else a URL in its wrapped line; a prompt's own link is no target.
pub fn link_at<T>(term: &Term<T>, point: Point) -> Option<String> {
    let point = character_at(term, point);
    if let Some(link) = term.grid()[point]
        .hyperlink()
        .filter(|link| link.uri() != prompts::LINK)
    {
        return Some(link.uri().to_string());
    }
    url_at(term, point).map(|(url, _, _)| url.to_string())
}

fn character_at<T>(term: &Term<T>, mut point: Point) -> Point {
    if term.grid()[point].flags.contains(Flags::WIDE_CHAR_SPACER) {
        point.column -= 1;
    }
    point
}

pub(super) fn hit_at<T>(term: &Term<T>, point: Point) -> Option<RangeInclusive<Point>> {
    let grid = term.grid();
    let top = Line(-(grid.display_offset() as i32));
    let first_visible = Point::new(top, Column(0));
    let last_visible = Point::new(top + term.screen_lines() - 1, term.last_column());
    if !(first_visible..=last_visible).contains(&point) {
        return None;
    }
    let point = character_at(term, point);
    if let Some(link) = grid[point]
        .hyperlink()
        .filter(|link| link.uri() != prompts::LINK)
    {
        let (mut first, mut last) = (point, point);
        while first > first_visible {
            let previous = first.sub(term, Boundary::Grid, 1);
            if grid[previous].hyperlink().as_ref() != Some(&link) {
                break;
            }
            first = previous;
        }
        while last < last_visible {
            let next = last.add(term, Boundary::Grid, 1);
            if grid[next].hyperlink().as_ref() != Some(&link) {
                break;
            }
            last = next;
        }
        return Some(first..=last);
    }
    let (_, bytes, mut cell) = url_at(term, point)?;
    let (mut byte, mut first) = (0, None);
    for _ in 0..URL_CELLS {
        let content = &grid[cell];
        if !spacer(content) {
            let end = byte
                + content.c.len_utf8()
                + content
                    .zerowidth()
                    .into_iter()
                    .flatten()
                    .map(|ch| ch.len_utf8())
                    .sum::<usize>();
            if end > bytes.start {
                first.get_or_insert(cell);
            }
            if end >= bytes.end {
                let last = if content.flags.contains(Flags::WIDE_CHAR) {
                    cell.add(term, Boundary::Grid, 1)
                } else {
                    cell
                };
                return Some(first?..=last);
            }
            byte = end;
        }
        cell = cell.add(term, Boundary::Grid, 1);
    }
    None
}

fn spacer(cell: &Cell) -> bool {
    cell.flags
        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
}

fn token<T>(term: &Term<T>, point: Point) -> Option<RangeInclusive<Point>> {
    let grid = term.grid();
    let separator = |point: Point| {
        let cell = &grid[point];
        !spacer(cell) && (cell.c.is_whitespace() || matches!(cell.c, '<' | '>' | '"' | '\'' | '`'))
    };
    if separator(point) {
        return None;
    }
    let (mut first, mut last, mut count) = (point, point, 1);
    loop {
        let previous = first.sub(term, Boundary::Grid, 1);
        if previous == first
            || (first.column == Column(0) && !grid[previous].flags.contains(Flags::WRAPLINE))
            || separator(previous)
        {
            break;
        }
        if count == URL_CELLS {
            return None;
        }
        first = previous;
        count += 1;
    }
    loop {
        let next = last.add(term, Boundary::Grid, 1);
        if next == last
            || (last.column == term.last_column() && !grid[last].flags.contains(Flags::WRAPLINE))
            || separator(next)
        {
            break;
        }
        if count == URL_CELLS {
            return None;
        }
        last = next;
        count += 1;
    }
    Some(first..=last)
}

fn url_at<T>(term: &Term<T>, point: Point) -> Option<(SharedString, Range<usize>, Point)> {
    let grid = term.grid();
    let token = token(term, point)?;
    let mut cell = *token.start();
    let (mut text, mut at) = (String::new(), 0);
    loop {
        if cell == point {
            at = text.len();
        }
        if !spacer(&grid[cell]) {
            for ch in
                std::iter::once(&grid[cell].c).chain(grid[cell].zerowidth().into_iter().flatten())
            {
                if text.len() + ch.len_utf8() > URL_BYTES {
                    return None;
                }
                text.push(*ch);
            }
        }
        if cell == *token.end() {
            break;
        }
        cell = cell.add(term, Boundary::Grid, 1);
    }
    links(&text)
        .into_iter()
        .find_map(|(bytes, target)| match target {
            Target::Url(url) if bytes.contains(&at) => Some((url, bytes, *token.start())),
            _ => None,
        })
}
