//! Local lines or mouse reports, from gpui's units per system.

use gpui::{Pixels, ScrollDelta, ScrollEvent};

/// Lines per gpui line: macOS's notch scrolls 3, as Ghostty's.
const NOTCH: f32 = if cfg!(target_os = "macos") { 3. } else { 1. };
/// Windows' one screen at a time, in lines a notch.
const PAGE: f32 = u32::MAX as f32;

/// Whole local lines or Windows reporting notches; `rest` keeps parts.
pub fn lines(
    rest: &mut f32,
    event: &ScrollEvent,
    height: Pixels,
    rows: usize,
    reporting: bool,
    settings: impl FnOnce() -> Option<(f32, f32)>,
) -> Option<i32> {
    let page = rows as f32;
    let travel = match event.delta {
        ScrollDelta::Pixels(delta) => delta.y / height,
        // gpui gives Shift's notch sideways on Windows and Linux.
        ScrollDelta::Lines(delta) if event.modifiers.shift && delta.y == 0. && delta.x != 0. => {
            let (lines, chars) = settings()?;
            if lines == PAGE {
                delta.x / chars * page
            } else {
                delta.x * lines / chars * NOTCH
            }
        }
        ScrollDelta::Lines(delta) if delta.y == 0. => 0.,
        ScrollDelta::Lines(delta) => {
            let (lines, _) = settings()?;
            if cfg!(windows) && reporting {
                if lines == 0. { 0. } else { delta.y / lines }
            } else if lines == PAGE {
                // A paged notch's parts scroll their share of a screen.
                delta.y / PAGE * page
            } else {
                delta.y * NOTCH
            }
        }
    };
    whole(rest, travel, page, event)
}

/// Whole notches, a trackpad's lines among them, for the font's size; `rest` keeps parts.
pub fn notches(
    rest: &mut f32,
    event: &ScrollEvent,
    height: Pixels,
    settings: impl FnOnce() -> Option<(f32, f32)>,
) -> Option<i32> {
    let travel = match event.delta {
        ScrollDelta::Pixels(delta) => delta.y / height,
        ScrollDelta::Lines(delta) => {
            let lines = if cfg!(windows) {
                settings()?.0
            } else if cfg!(target_os = "linux") {
                LINUX
            } else {
                1.
            };
            if lines == 0. { 0. } else { delta.y / lines }
        }
    };
    whole(rest, travel, ZOOM, event)
}

/// gpui's lines a Linux notch.
const LINUX: f32 = 3.;
/// Notches one event zooms at most.
const ZOOM: f32 = 10.;

/// `travel` added to `rest`, within `most`; the whole part taken out.
fn whole(rest: &mut f32, travel: f32, most: f32, event: &ScrollEvent) -> Option<i32> {
    if travel.is_nan() {
        log::error!("wheel: {:?} moves no number of lines", event.delta);
        return None;
    }
    *rest = (*rest + travel).clamp(-most, most);
    // A notch's f32 parts can sum short of the line.
    if (*rest - rest.round()).abs() < 1e-3 {
        *rest = rest.round();
    }
    let lines = rest.trunc();
    *rest -= lines;
    Some(lines as i32)
}

/// Windows' wheel lines and characters, read when gpui reads them.
#[cfg(windows)]
static KEPT: std::sync::OnceLock<(f32, f32)> = std::sync::OnceLock::new();

/// Reads Windows' wheel settings as the main window opens.
#[cfg(windows)]
pub fn keep() -> anyhow::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES, SystemParametersInfoW,
    };
    let setting = |action, name| {
        let mut value = 0u32;
        let read = unsafe { SystemParametersInfoW(action, 0, (&raw mut value).cast(), 0) } != 0;
        anyhow::ensure!(read, "wheel: Windows' {name} do not read");
        Ok(value as f32)
    };
    let kept = (
        setting(SPI_GETWHEELSCROLLLINES, "lines a notch")?,
        setting(SPI_GETWHEELSCROLLCHARS, "characters a sideways notch")?,
    );
    anyhow::ensure!(
        KEPT.set(kept).is_ok(),
        "wheel: a second window keeps Windows' settings"
    );
    log::info!(
        "wheel: Windows sets {} lines a notch and {} characters a sideways one",
        kept.0,
        kept.1
    );
    Ok(())
}

/// The lines and characters a notch, as `keep` read them.
#[cfg(windows)]
pub fn settings() -> Option<(f32, f32)> {
    let kept = KEPT.get().copied();
    if kept.is_none() {
        log::error!("wheel: Windows' settings were not kept as the window opened");
    }
    kept
}

/// Off Windows a notch keeps gpui's own lines.
#[cfg(not(windows))]
pub fn settings() -> Option<(f32, f32)> {
    Some((1., 1.))
}
