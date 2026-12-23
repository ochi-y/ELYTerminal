//! A session's status mark: 3 by 3 dots in its state's color, every mark stepping on one clock.

use std::{
    cmp::Ordering,
    f64::consts::TAU,
    sync::OnceLock,
    time::{Duration, Instant},
};

use gpui::{Div, Hsla, ParentElement, Styled, div};

/// The dots' beat: while a mark moves, the window draws at each step, not at every frame.
pub const STEP: Duration = Duration::from_millis(80);

/// What a mark shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// A ripple from the centre; with progress, the outer ring fills clockwise from the top.
    Working(Option<u8>),
    /// Lit, with two quick dips.
    Waiting,
    /// A program's error, or a failed last command.
    Error,
    Done,
    Idle,
}

/// One ripple, in seconds, and how far a dot one dot out from the centre lags it.
const RIPPLE: f64 = 1.2;
const LAG: f64 = 0.3;
/// Steps in one round of a waiting mark's dips.
const BLINK: u64 = 20;
/// A working dot at its lowest, a waiting mark in a dip, and a dot outside a settled shape.
const DIM: f32 = 0.35;
const DIP: f32 = 0.25;
const FAINT: f32 = 0.12;
/// Steps a settled shape's dot takes to light, and between one dot and the next.
const FADE: u64 = 2;
const STAGGER: u64 = 1;
/// The outer ring clockwise from the top, then the centre: the order progress fills.
const FILL: [usize; 9] = [1, 2, 5, 8, 7, 6, 3, 0, 4];

/// A settled look's dots in the order they light, and how bright they end; none for a look that keeps moving.
fn shape(look: Look) -> Option<(&'static [usize], f32)> {
    match look {
        Look::Working(_) | Look::Waiting => None,
        Look::Error => Some((&[0, 4, 8, 2, 6], 1.0)),
        Look::Done => Some((&[3, 7, 5, 2], 1.0)),
        Look::Idle => Some((&FILL[..8], 0.6)),
    }
}

fn steps(time: Duration) -> u64 {
    (time.as_millis() / STEP.as_millis()) as u64
}

/// A dot's brightness `t` seconds into its ripple.
fn crest(t: f64) -> f32 {
    let wave = 0.5 + 0.5 * (TAU * t / RIPPLE).cos();
    DIM + (1.0 - DIM) * wave as f32
}

/// Each dot's opacity, row by row, `clock` on the marks' clock and `held` after the look began.
pub fn dots(look: Look, clock: Duration, held: Duration) -> [f32; 9] {
    let t = steps(clock) as f64 * STEP.as_secs_f64();
    let mut levels = [DIM; 9];
    match look {
        Look::Working(None) => {
            for (dot, level) in levels.iter_mut().enumerate() {
                let (x, y) = ((dot % 3) as f64 - 1.0, (dot / 3) as f64 - 1.0);
                *level = crest(t - x.hypot(y) * LAG);
            }
        }
        Look::Working(Some(progress)) => {
            let filled = (usize::from(progress) * FILL.len() / 100).min(FILL.len() - 1);
            for (rank, &dot) in FILL.iter().enumerate() {
                levels[dot] = match rank.cmp(&filled) {
                    Ordering::Less => 1.0,
                    Ordering::Equal => crest(t),
                    Ordering::Greater => DIM,
                };
            }
        }
        Look::Waiting => {
            let dip = matches!(steps(clock) % BLINK, 0 | 1 | 4 | 5);
            levels = [if dip { DIP } else { 1.0 }; 9];
        }
        settled => {
            let (shape, bright) = shape(settled).expect("a settled look has a shape");
            levels = [FAINT; 9];
            let held = steps(held);
            for (rank, &dot) in shape.iter().enumerate() {
                let lit = held.saturating_sub(rank as u64 * STAGGER).min(FADE) as f32 / FADE as f32;
                levels[dot] = bright * lit + FAINT * (1.0 - lit);
            }
        }
    }
    levels
}

/// Whether a mark still changes `held` after its look began: work and waiting always, a settled shape until it is drawn.
pub fn moves(look: Look, held: Duration) -> bool {
    shape(look).is_none_or(|(shape, _)| steps(held) < (shape.len() as u64 - 1) * STAGGER + FADE)
}

/// Time on the clock every mark steps to, so marks move together.
fn clock(now: Instant) -> Duration {
    static START: OnceLock<Instant> = OnceLock::new();
    now.saturating_duration_since(*START.get_or_init(|| now))
}

/// How long until the clock's next step, a little past it.
pub fn wait(now: Instant) -> Duration {
    let into = clock(now).as_nanos() % STEP.as_nanos();
    STEP - Duration::from_nanos(into as u64) + Duration::from_millis(2)
}

/// The mark's dots in `color`, `now`, its look shown since `since`.
pub fn lattice(look: Look, color: Hsla, now: Instant, since: Instant) -> Div {
    let levels = dots(look, clock(now), now.saturating_duration_since(since));
    div()
        .grid()
        .grid_cols(3)
        .gap_0p5()
        .children(levels.map(|level| div().size_1().rounded_full().bg(color.opacity(level))))
}
