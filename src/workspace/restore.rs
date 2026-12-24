//! The sessions saved as they change and opened again at the next start.

use std::sync::{Arc, Mutex};

use gpui::{App, Axis, Context, EntityId, Global, Subscription, Window};

use super::{Workspace, groups::Group};
use crate::{
    sessions::{
        Layout, Program,
        saved::{self, Saved, SavedGroup, SavedLayout, SavedSession},
    },
    settings::{SettingsStore, save},
    term::shell::Start,
};

/// Whether this run keeps its sessions: not one given a folder, a program or a handed console.
pub struct Keeps(pub bool);

impl Global for Keeps {}

/// The latest snapshot requested and the lock shared by background saves and the final write.
pub struct Kept {
    last: Option<Arc<Saved>>,
    writing: Arc<Mutex<()>>,
    _changes: Subscription,
    _quit: Subscription,
}

impl Kept {
    /// Watch the workspace even while the window is minimized and draws no frames.
    pub fn new(cx: &mut Context<Workspace>) -> Self {
        let quit = cx.on_app_quit(|this, cx| {
            this.flush(cx);
            async {}
        });
        Self {
            last: None,
            writing: Arc::default(),
            _changes: cx.observe_self(Workspace::keep),
            _quit: quit,
        }
    }
}

fn write(now: &Saved) {
    if let Err(error) = saved::path().and_then(|path| save(&path, now, "sessions")) {
        log::error!("{error:#}");
    }
}

/// Windows may end shells before it asks the terminal to quit.
fn shutting_down() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
        unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
    }
    #[cfg(not(windows))]
    false
}

/// `layout`'s panes as saved; a pane `-e` or Windows started is left out, a split losing a part becomes the other.
fn layout_saved(
    layout: &Layout,
    pane: &impl Fn(EntityId) -> Option<SavedLayout>,
) -> Option<SavedLayout> {
    match layout {
        Layout::Pane(id) => pane(*id),
        Layout::Split(axis, share, first, second) => {
            match (layout_saved(first, pane), layout_saved(second, pane)) {
                (Some(first), Some(second)) => Some(SavedLayout::Split {
                    down: *axis == Axis::Vertical,
                    share: *share,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (one, other) => one.or(other),
            }
        }
    }
}

/// `saved` with its panes' terminals `ids`, in their order; a pane that did not start is left out.
fn layout_of(
    saved: &SavedLayout,
    ids: &mut impl Iterator<Item = Option<EntityId>>,
) -> Option<Layout> {
    match saved {
        SavedLayout::Pane { .. } => ids.next().flatten().map(Layout::Pane),
        SavedLayout::Split {
            down,
            share,
            first,
            second,
        } => {
            let axis = if *down {
                Axis::Vertical
            } else {
                Axis::Horizontal
            };
            match (layout_of(first, ids), layout_of(second, ids)) {
                (Some(first), Some(second)) => Some(Layout::Split(
                    axis,
                    *share,
                    Box::new(first),
                    Box::new(second),
                )),
                (one, other) => one.or(other),
            }
        }
    }
}

impl Workspace {
    /// What the next start would open of this window's sessions.
    fn snapshot(&self, cx: &App) -> Saved {
        let mut sessions = Vec::new();
        let mut shown = 0;
        for (index, session) in self.sessions.iter().enumerate() {
            // A session Windows handed over is its launcher's, its splits too.
            if session
                .panes
                .iter()
                .any(|pane| pane.terminal.read(cx).handed())
            {
                continue;
            }
            let pane = |id: EntityId| {
                let pane = session.panes.iter().find(|pane| pane.id() == id)?;
                (!pane.program.written).then(|| SavedLayout::Pane {
                    shell: pane.program.shell.clone(),
                    args: pane.program.args.clone(),
                    folder: pane.folder.clone(),
                })
            };
            let Some(layout) = layout_saved(&session.layout, &pane) else {
                continue;
            };
            if index == self.active {
                shown = sessions.len();
            }
            let order = session.layout.order();
            let kept: Vec<EntityId> = (order.iter().copied())
                .filter(|id| pane(*id).is_some())
                .collect();
            let focused = kept
                .iter()
                .position(|id| *id == session.pane().id())
                .unwrap_or(0);
            sessions.push(SavedSession {
                name: session.name.clone(),
                group: session.group,
                focused,
                layout,
            });
        }
        let groups = (self.groups.iter())
            .filter(|group| {
                sessions
                    .iter()
                    .any(|session| session.group == Some(group.id))
            })
            .map(|group| SavedGroup {
                id: group.id,
                name: group.name.clone(),
            })
            .collect();
        Saved {
            sessions,
            groups,
            shown,
        }
    }

    /// Whether this run keeps its sessions and the settings ask for it.
    fn keeps(cx: &App) -> bool {
        let keeps = cx.try_global::<Keeps>().is_some_and(|keeps| keeps.0);
        keeps && SettingsStore::get(cx).restore_sessions
    }

    /// Saves what the workspace holds at once, as the window closes or the app quits.
    pub(super) fn flush(&mut self, cx: &mut Context<Self>) {
        if !Self::keeps(cx) {
            return;
        }
        if shutting_down() {
            log::info!("sessions: keeping the layout from before Windows shutdown");
        } else {
            self.kept.last = Some(Arc::new(self.snapshot(cx)));
        }
        if let Some(now) = &self.kept.last {
            let _writing = self.kept.writing.lock().expect("sessions: writer panicked");
            write(now);
        }
    }

    /// Queue changes immediately. Only the latest snapshot still has an owner when its write begins.
    pub(super) fn keep(&mut self, cx: &mut Context<Self>) {
        if !Self::keeps(cx) || shutting_down() {
            return;
        }
        let now = self.snapshot(cx);
        if self.kept.last.as_deref() == Some(&now) {
            return;
        }
        let pending = Arc::downgrade(self.kept.last.insert(Arc::new(now)));
        let writing = self.kept.writing.clone();
        cx.background_executor()
            .spawn(async move {
                let _writing = writing.lock().expect("sessions: writer panicked");
                if let Some(now) = pending.upgrade() {
                    write(&now);
                }
            })
            .detach();
    }

    /// Opens the rest of `saved`, whose first session's first pane this window opened with.
    pub fn restore(&mut self, saved: Saved, window: &mut Window, cx: &mut Context<Self>) {
        self.groups = (saved.groups.iter())
            .map(|group| Group {
                id: group.id,
                name: group.name.clone(),
                editing: None,
            })
            .collect();
        let mut opened = Vec::new();
        for (index, session) in saved.sessions.iter().enumerate() {
            let mut ids = Vec::new();
            for (place, (shell, args, folder)) in session.layout.panes().into_iter().enumerate() {
                if index == 0 && place == 0 {
                    ids.push(Some(self.sessions[0].panes[0].id()));
                    continue;
                }
                let program = Program {
                    shell: shell.to_string(),
                    args: args.to_vec(),
                    ..Program::default()
                };
                let started = match self.started(&program, Start::In(folder.to_path_buf()), cx) {
                    Ok(started) => started,
                    Err(error) => {
                        log::error!(
                            "sessions: a pane of session {} does not start: {error:#}",
                            index + 1
                        );
                        ids.push(None);
                        continue;
                    }
                };
                if ids.iter().all(Option::is_none) {
                    self.add(started, program, window, cx);
                    ids.push(Some(self.sessions[self.sessions.len() - 1].panes[0].id()));
                } else {
                    let pane = self.pane(started, program, window, cx);
                    ids.push(Some(pane.id()));
                    let last = self.sessions.len() - 1;
                    self.sessions[last].panes.push(pane);
                }
            }
            let Some(layout) = layout_of(&session.layout, &mut ids.iter().copied()) else {
                continue;
            };
            let last = self.sessions.len() - 1;
            let restored = &mut self.sessions[last];
            let focused = ids.get(session.focused).copied().flatten();
            restored.focused = (restored.panes.iter())
                .position(|pane| Some(pane.id()) == focused)
                .unwrap_or(0);
            restored.layout = layout;
            restored.name = session.name.clone();
            restored.group = session.group;
            opened.push((index, restored.id));
        }
        log::info!(
            "sessions: {} of {} open again",
            opened.len(),
            saved.sessions.len()
        );
        let shown = (opened.iter())
            .find(|(index, _)| *index == saved.shown)
            .or(opened.first())
            .map(|(_, id)| *id);
        self.arrange();
        let index = (self.sessions.iter())
            .position(|session| Some(session.id) == shown)
            .unwrap_or(0);
        self.select(index, window, cx);
    }
}
