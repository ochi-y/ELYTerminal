//! Each row's grounds, edge cells' carried to the box's edges.

use gpui::{Bounds, Pixels, Point, Size, Window, fill, point};

use super::{Look, grounds};
use crate::term::frame::Frame;

/// Every row's grounds; `look.extend_edges` carries edge spans outward.
pub(super) fn paint(
    frame: &Frame,
    bounds: Bounds<Pixels>,
    origin: Point<Pixels>,
    look: &Look,
    window: &mut Window,
) {
    let rows = frame.rows.len();
    for (index, row) in frame.rows.iter().enumerate() {
        for (column, count, bg) in grounds(row) {
            let span = (index, column, count);
            let at = quad(
                bounds,
                origin,
                look.cell,
                (rows, row.keeps, look.extend_edges),
                span,
            );
            window.paint_quad(fill(at, bg));
        }
    }
}

/// Where one span's ground paints in the box.
fn quad(
    bounds: Bounds<Pixels>,
    origin: Point<Pixels>,
    cell: Size<Pixels>,
    (rows, keeps, extend): (usize, bool, bool),
    (index, column, count): (usize, usize, usize),
) -> Bounds<Pixels> {
    let columns = (bounds.size.width / cell.width).floor() as usize;
    let lines = (bounds.size.height / cell.height).floor() as usize;
    let x = |column: usize| origin.x + cell.width * column as f32;
    let top = origin.y + cell.height * index as f32;
    let below = match extend && index + 1 == lines && rows == lines && !keeps {
        true => bounds.bottom().max(top + cell.height),
        false => top + cell.height,
    };
    let end = match extend && column + count == columns {
        true => bounds.right().max(x(columns)),
        false => x(column + count),
    };
    Bounds::from_corners(point(x(column), top), point(end, below))
}
