use gpui::{App, Global};

use crate::settings::{FONT_SIZE, Settings, SettingsStore};

/// Temporary offset from Ctrl-scroll.
#[derive(Default)]
pub struct Enlarged(f32);

impl Global for Enlarged {}

/// The font size the terminal draws.
pub fn size(cx: &App) -> f32 {
    shown(SettingsStore::get(cx).font_size, cx.global::<Enlarged>().0)
}

/// Keyboard and menu changes save the displayed size. Reset first clears any wheel zoom.
pub fn step(by: Option<f32>, cx: &mut App) {
    let next = match by {
        Some(by) => shown(size(cx), by),
        None if cx.global::<Enlarged>().0 != 0.0 => SettingsStore::get(cx).font_size,
        None => Settings::default().font_size,
    };
    if let Err(error) = SettingsStore::update(cx, |settings| settings.font_size = next) {
        log::error!("zoom: could not save font size {next}: {error:#}");
        return;
    }
    cx.set_global(Enlarged::default());
    log::info!("zoom: terminal font size is {next} points");
}

/// Ctrl-scroll changes only the current view.
pub fn wheel(by: f32, cx: &mut App) {
    let setting = SettingsStore::get(cx).font_size;
    let enlarged = shown(size(cx), by) - setting;
    cx.set_global(Enlarged(enlarged));
    log::info!(
        "zoom: the terminal's font is {} points, {enlarged:+} on the setting",
        shown(setting, enlarged)
    );
}

fn shown(setting: f32, enlarged: f32) -> f32 {
    (setting + enlarged).clamp(*FONT_SIZE.start(), *FONT_SIZE.end())
}
