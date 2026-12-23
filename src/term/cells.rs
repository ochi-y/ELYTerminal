//! The main window sized to a count of cells once the shown pane lays out.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use gpui::{App, Context, Pixels, Size, Window, px, size};

use super::view::TerminalView;
use crate::settings::WINDOW;

/// How long the window may take to settle at the cells asked.
const SETTLE: Duration = Duration::from_secs(2);

/// How many times a window put back to its size before the ask is asked again.
const AGAIN: u8 = 3;

/// The count of arms, so each timer ends only its own.
static ARMS: AtomicU64 = AtomicU64::new(0);

/// The cells a terminal's window is sized to, while it settles.
pub(super) struct Opening {
    arm: u64,
    cells: (u16, u16),
    fits: (u16, u16),
    /// The viewport last asked.
    asked: Option<Size<Pixels>>,
    /// The viewport and grid where the grid last moved, each side apart.
    moved: Option<(Size<Pixels>, Size<Pixels>)>,
    /// The viewport before the first ask.
    from: Option<Size<Pixels>>,
    /// Whether the grid held the cells, and whether it then went back short.
    held: bool,
    short: bool,
    again: u8,
}

impl Opening {
    /// Arms `view`, which gives up once `SETTLE` passes unless armed again.
    pub(super) fn arm(cells: (u16, u16), cx: &mut Context<TerminalView>) -> Self {
        let arm = ARMS.fetch_add(1, Ordering::Relaxed) + 1;
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(SETTLE).await;
            view.update(cx, |view, _| settle(&mut view.opening, arm))
        })
        .detach();
        Self {
            arm,
            ..Self::new(cells)
        }
    }

    fn new(cells: (u16, u16)) -> Self {
        Self {
            arm: 0,
            cells,
            fits: (0, 0),
            asked: None,
            moved: None,
            from: None,
            held: false,
            short: false,
            again: 0,
        }
    }
}

/// Ends `opening` if it is still the arm `arm`, warning when it settled short.
fn settle(opening: &mut Option<Opening>, arm: u64) {
    if opening.as_ref().is_none_or(|opening| opening.arm != arm) {
        return;
    }
    if let Some(opening) = opening.take()
        && opening.fits != opening.cells
    {
        let (fits, (columns, rows)) = (opening.fits, opening.cells);
        log::warn!(
            "app: the shown pane holds {} by {} cells, not {columns} by {rows}; the system kept its size",
            fits.0,
            fits.1
        );
    }
}

/// What the window does next at a layout.
#[derive(Debug, PartialEq)]
enum Step {
    Fits,
    Wait,
    Ask(Size<Pixels>),
    /// The window went back to its size before the ask, so it asks again.
    Again(Size<Pixels>),
    /// It ends short; the words say what holds it.
    Held(&'static str),
}

/// Resizes the window until a grid of `grid` holds the cells asked, or it settles short.
pub(super) fn follow(
    opening: &mut Option<Opening>,
    grid: Size<Pixels>,
    cell: Size<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(asked) = opening else { return };
    let (columns, rows) = asked.cells;
    if window.is_maximized() || window.is_fullscreen() {
        let after = if asked.held {
            ", after it held them"
        } else {
            ""
        };
        log::info!(
            "app: the window is maximized or full screen, not sized to {columns} by {rows} cells{after}"
        );
        *opening = None;
        return;
    }
    let viewport = window.viewport_size();
    // The compositor places a Wayland window, so its origin tells nothing.
    let placed = !crate::pet::wayland(window);
    let room = window.display(cx).filter(|_| placed).map(|display| {
        let (outer, area) = (window.bounds(), display.visible_bounds());
        size(
            area.right() - outer.left() - (outer.size.width - viewport.width),
            area.bottom() - outer.top() - (outer.size.height - viewport.height),
        )
    });
    match step(asked, viewport, grid, cell, room, window.scale_factor()) {
        Step::Wait => {}
        Step::Fits => log::info!("app: the shown pane holds {columns} by {rows} cells"),
        Step::Held(by) => {
            let fits = asked.fits;
            log::warn!(
                "app: {by} holds {} by {} cells, not {columns} by {rows}",
                fits.0,
                fits.1
            );
            *opening = None;
        }
        Step::Ask(to) => {
            log::info!("app: the window resizes to {to:?} for {columns} by {rows} cells");
            window.defer(cx, move |window, _| window.resize(to));
        }
        Step::Again(to) => {
            log::warn!(
                "app: the window went back to {viewport:?}; it resizes to {to:?} again for {columns} by {rows} cells"
            );
            window.defer(cx, move |window, _| window.resize(to));
        }
    }
}

/// The next step for `opening` at a layout of `grid` in `viewport`, at `scale`.
fn step(
    opening: &mut Opening,
    viewport: Size<Pixels>,
    grid: Size<Pixels>,
    cell: Size<Pixels>,
    room: Option<Size<Pixels>>,
    scale: f32,
) -> Step {
    opening.fits = (
        (grid.width / cell.width).floor() as u16,
        (grid.height / cell.height).floor() as u16,
    );
    let fits = opening.fits == opening.cells;
    if opening.held {
        return match (fits, opening.from.zip(opening.asked)) {
            (true, _) if opening.short => {
                opening.short = false;
                Step::Fits
            }
            (false, Some((from, to)))
                if !opening.short
                    && near(viewport.width, from.width)
                    && near(viewport.height, from.height) =>
            {
                if opening.again == AGAIN {
                    return Step::Held("the system");
                }
                (opening.again, opening.short) = (opening.again + 1, true);
                Step::Again(to)
            }
            _ => Step::Wait,
        };
    }
    if fits {
        opening.held = true;
        return Step::Fits;
    }
    if let Some(to) = opening.asked
        && (!near(viewport.width, to.width) || !near(viewport.height, to.height))
    {
        return Step::Wait;
    }
    let device = 1. / scale;
    let moved = opening.moved.get_or_insert((viewport, grid));
    // Each grid edge snaps apart; two device pixels pass.
    let held = |at: &mut Pixels, was: &mut Pixels, viewport: Pixels, grid: Pixels| {
        if (*was - grid).abs() >= px(0.01) {
            (*at, *was) = (viewport, grid);
            return false;
        }
        *at - viewport >= px(2. * device * (viewport / grid))
    };
    let (at, was) = moved;
    let across = held(&mut at.width, &mut was.width, viewport.width, grid.width);
    let down = held(
        &mut at.height,
        &mut was.height,
        viewport.height,
        grid.height,
    );
    if across || down {
        return Step::Held("the layout");
    }
    let want = sized(viewport, grid, cell, opening.cells);
    let clamped = within(want, room);
    // 16384 device pixels, the settings' largest and a common texture limit.
    let (least, most) = (px(*WINDOW.start()), px(*WINDOW.end() * device.min(1.)));
    let to = size(
        clamped.width.clamp(least, most),
        clamped.height.clamp(least, most),
    );
    if near(to.width, viewport.width) && near(to.height, viewport.height) {
        return Step::Held(if to.width > clamped.width || to.height > clamped.height {
            "the least window"
        } else if to != clamped {
            "the largest window"
        } else {
            "the screen"
        });
    }
    opening.from.get_or_insert(viewport);
    opening.asked = Some(to);
    Step::Ask(to)
}

/// Whether two lengths lie within a pixel.
fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() < px(1.)
}

/// `want`, each side no larger than `room` where that is known.
fn within(want: Size<Pixels>, room: Option<Size<Pixels>>) -> Size<Pixels> {
    room.map_or(want, |room| {
        size(want.width.min(room.width), want.height.min(room.height))
    })
}

/// The viewport whose grid, now `grid`, holds `cells` with half a cell to spare.
fn sized(
    viewport: Size<Pixels>,
    grid: Size<Pixels>,
    cell: Size<Pixels>,
    cells: (u16, u16),
) -> Size<Pixels> {
    let want = size(
        cell.width * (f32::from(cells.0) + 0.5),
        cell.height * (f32::from(cells.1) + 0.5),
    );
    size(
        viewport.width + want.width - grid.width,
        viewport.height + want.height - grid.height,
    )
}
