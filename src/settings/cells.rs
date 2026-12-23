//! The columns and rows the main window opens at.

use std::ops::RangeInclusive;

use super::within;

pub const COLUMNS: RangeInclusive<u16> = 20..=500;
pub const ROWS: RangeInclusive<u16> = 5..=200;

/// Both 0 for none, else both in range.
pub(super) fn check(cells: (u16, u16)) -> anyhow::Result<()> {
    match cells {
        (0, 0) => Ok(()),
        (0, _) | (_, 0) => anyhow::bail!("window_columns and window_rows are set together"),
        (columns, rows) => {
            within("window_columns", columns, &COLUMNS)?;
            within("window_rows", rows, &ROWS)
        }
    }
}
