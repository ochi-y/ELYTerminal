//! Ely's window on X11: gpui's popup, which no window manager places, put on an edge of the main window's pane and just above it.

use anyhow::{Context as _, bail};
use gpui::{Bounds, Pixels, Window, px};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::{
    protocol::{
        randr::ConnectionExt as _,
        xproto::{Atom, AtomEnum, ConfigureWindowAux, ConnectionExt as _, StackMode},
    },
    rust_connection::RustConnection,
};

use super::{Edge, HEAD, ROOM, edge, left, pane};

/// Her X window, the main one, a connection of her own to their server, and the atom of the work area its window manager names.
pub struct Glue {
    connection: RustConnection,
    pet: u32,
    main: u32,
    workarea: Atom,
}

impl Glue {
    pub fn new(pet: &Window, main: &Window) -> anyhow::Result<Self> {
        let (pet, main) = (native(pet)?, native(main)?);
        // gpui opens $DISPLAY too; a window's place belongs to whoever asks.
        let (connection, _) = x11rb::connect(None).context("pet: no X server")?;
        let workarea = (connection.intern_atom(false, b"_NET_WORKAREA"))?
            .reply()
            .context("pet: the work area's atom")?
            .atom;
        let glue = Self {
            connection,
            pet,
            main,
            workarea,
        };
        let (root, _) = glue.frame()?;
        let monitors = glue.monitors(root)?.len();
        match glue.work_top(root)? {
            Some(top) => {
                log::info!("pet: {monitors} monitors; the work area starts {top} pixels down")
            }
            None => log::info!(
                "pet: {monitors} monitors; the window manager names no work area, so each monitor's top bounds her"
            ),
        }
        Ok(glue)
    }

    /// Stands her on the main window's pane, on its top edge while her box fits under the top of the monitor holding most of the pane, or of the work area where that lies lower, else on its bottom edge, `at` in as far as its width allows, stacked just above the main window's frame, and gives the edge.
    pub fn place(&self, main: &Window, at: f32) -> anyhow::Result<Edge> {
        self.put(main.scale_factor(), pane(main), at)
    }

    /// The pointer's root x in pixels, and `scale`.
    pub fn pointer(&self, scale: f32) -> anyhow::Result<(f32, f32)> {
        let reply = (self.connection)
            .query_pointer(self.pet)?
            .reply()
            .context("pet: the pointer's place")?;
        Ok((f32::from(reply.root_x), scale))
    }

    /// Places her at `scale` on an edge of `pane`, in the main window's points.
    fn put(&self, scale: f32, pane: Bounds<Pixels>, at: f32) -> anyhow::Result<Edge> {
        let (root, frame) = self.frame()?;
        let origin = (self.connection)
            .translate_coordinates(self.main, root, 0, 0)?
            .reply()
            .context("pet: the main window's place")?;
        let down = |y: Pixels| i32::from(origin.dst_y) + (f32::from(y) * scale).round() as i32;
        let across = |x: Pixels| i32::from(origin.dst_x) + (f32::from(x) * scale).round() as i32;
        let (west, top) = (across(pane.origin.x), down(pane.origin.y));
        let rect = [
            west,
            top,
            across(pane.right()) - west,
            down(pane.bottom()) - top,
        ];
        let usable = usable(&self.monitors(root)?, self.work_top(root)?, rect);
        let edge = edge(usable.map_or(0.0, |usable| (top - usable) as f32 / scale));
        let bottom = down(match edge {
            Edge::Top => pane.origin.y,
            Edge::Bottom => pane.bottom(),
        });
        let aux = ConfigureWindowAux::new()
            .x(across(pane.origin.x + px(left(pane, edge, at))))
            .y(bottom - ((HEAD + ROOM) * scale).round() as i32)
            .sibling(frame)
            .stack_mode(StackMode::ABOVE);
        (self.connection)
            .configure_window(self.pet, &aux)?
            .check()
            .context("pet: the X server did not move her window")?;
        Ok(edge)
    }

    /// Each monitor's x, y, width and height on the root, as RandR names them.
    fn monitors(&self, root: u32) -> anyhow::Result<Vec<[i32; 4]>> {
        let reply = (self.connection)
            .randr_get_monitors(root, true)?
            .reply()
            .context("pet: the monitors")?;
        let monitors = reply.monitors.iter();
        Ok(monitors
            .map(|m| [m.x.into(), m.y.into(), m.width.into(), m.height.into()])
            .collect())
    }

    /// The top of the work area the window manager names in `_NET_WORKAREA`, its first desktop's, which managers keep alike; none where it names none.
    fn work_top(&self, root: u32) -> anyhow::Result<Option<i32>> {
        let reply = (self.connection)
            .get_property(false, root, self.workarea, AtomEnum::CARDINAL, 0, 4)?
            .reply()
            .context("pet: the work area")?;
        Ok(reply
            .value32()
            .and_then(|mut area| area.nth(1))
            .map(|top| top as i32))
    }

    /// Maps her window while the main one shows, and unmaps it while that hides.
    pub fn shown(&self, visible: bool) -> anyhow::Result<()> {
        let cookie = if visible {
            self.connection.map_window(self.pet)?
        } else {
            self.connection.unmap_window(self.pet)?
        };
        cookie
            .check()
            .context("pet: her window did not map or unmap")
    }

    /// The root, and the main window's top window under it: the frame a window manager put round it, or itself.
    fn frame(&self) -> anyhow::Result<(u32, u32)> {
        let mut window = self.main;
        loop {
            let tree = self.connection.query_tree(window)?.reply()?;
            if tree.parent == tree.root {
                return Ok((tree.root, window));
            }
            window = tree.parent;
        }
    }
}

/// The top of the room over a pane at `[x, y, width, height]`: the top of the monitor holding most of it, as Windows and macOS pick a window's display, or the work area's top `area` where that lies lower; none off every monitor.
fn usable(monitors: &[[i32; 4]], area: Option<i32>, pane: [i32; 4]) -> Option<i32> {
    let shared = |monitor: &&[i32; 4]| {
        let overlap = |i: usize| {
            let end = (monitor[i] + monitor[i + 2]).min(pane[i] + pane[i + 2]);
            i64::from((end - monitor[i].max(pane[i])).max(0))
        };
        overlap(0) * overlap(1)
    };
    let [_, top, _, _] = (monitors.iter())
        .filter(|monitor| shared(monitor) > 0)
        .max_by_key(shared)?;
    Some(area.map_or(*top, |area| area.max(*top)))
}

/// The X window gpui made for `window`.
fn native(window: &Window) -> anyhow::Result<u32> {
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|error| anyhow::anyhow!("pet: no native handle: {error:?}"))?;
    let RawWindowHandle::Xcb(xcb) = handle.as_raw() else {
        bail!("pet: not an X11 window");
    };
    Ok(xcb.window.get())
}
