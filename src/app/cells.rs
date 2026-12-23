//! The main window sized to the cells the settings name, at the start and at each change.

use gpui::{App, Context, WindowHandle};

use crate::{
    settings::{Settings, SettingsStore},
    workspace::Workspace,
};

/// Sizes `main` so its shown pane holds the cells the settings name, over the kept size, now and at each change.
pub fn in_cells(main: WindowHandle<Workspace>, cx: &mut App) -> anyhow::Result<()> {
    main.update(cx, |workspace, _, cx| watch(workspace, cx, arm))
}

/// Calls `arm` with the cells the settings name, now when set and at each change to a set pair.
fn watch<T: 'static>(
    this: &mut T,
    cx: &mut Context<T>,
    arm: fn(&mut T, (u16, u16), &mut Context<T>),
) {
    let mut cells = named(SettingsStore::get(cx));
    if cells != (0, 0) {
        arm(this, cells, cx);
    }
    cx.observe_global::<SettingsStore>(move |this, cx| {
        let now = named(SettingsStore::get(cx));
        if let Some((columns, rows)) = armed(cells, now) {
            log::info!("app: the initial size changes to {columns} by {rows} cells");
            arm(this, now, cx);
        }
        cells = now;
    })
    .detach();
}

fn named(settings: &Settings) -> (u16, u16) {
    (settings.window_columns, settings.window_rows)
}

/// The cells a change from `was` to `now` sizes the window to; none when off or unchanged.
fn armed(was: (u16, u16), now: (u16, u16)) -> Option<(u16, u16)> {
    (now != was && now != (0, 0)).then_some(now)
}

fn arm(workspace: &mut Workspace, cells: (u16, u16), cx: &mut Context<Workspace>) {
    let terminal = workspace.sessions()[workspace.shown()].terminal().clone();
    terminal.update(cx, |terminal, cx| {
        terminal.open_at(cells, cx);
        cx.notify();
    });
}
