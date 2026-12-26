use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use anyhow::Context as _;
use gpui::{App, Global};

use super::Settings;

/// The settings in force and the file they live in; the only writer of that file.
pub struct SettingsStore {
    settings: Settings,
    path: PathBuf,
}

impl Global for SettingsStore {}

impl SettingsStore {
    /// Loads `settings.json` from the folder `stored` names into the app.
    pub fn init(cx: &mut App) -> anyhow::Result<()> {
        let stored = crate::stored::stored()?;
        match &stored.data {
            Some(data) => log::info!(
                "settings: keeping data in {} beside the executable",
                data.display()
            ),
            None => log::info!(
                "settings: no data folder beside the executable; settings in {}, shell integration in {}",
                stored.settings.display(),
                stored.shell_integration.display()
            ),
        }
        let path = stored.settings.clone();
        let settings = load(&path)?;
        fonts(&settings, cx)
            .with_context(|| format!("settings: {} holds a bad value", path.display()))?;
        cx.set_global(Self { settings, path });
        Ok(())
    }

    pub fn get(cx: &App) -> &Settings {
        &cx.global::<Self>().settings
    }

    /// Applies `edit`, checks the result and saves it; a bad edit changes nothing.
    pub fn update(cx: &mut App, edit: impl FnOnce(&mut Settings)) -> anyhow::Result<()> {
        let store = cx.global::<Self>();
        let mut next = store.settings.clone();
        edit(&mut next);
        if next == store.settings {
            return Ok(());
        }
        next.validate()?;
        next.found(&store.settings)?;
        let (was, now) = (&store.settings, &next);
        if (
            &now.font_family,
            &now.font_fallbacks,
            &now.cjk_font,
            &now.interface_font,
        ) != (
            &was.font_family,
            &was.font_fallbacks,
            &was.cjk_font,
            &was.interface_font,
        ) {
            fonts(&next, cx)?;
        }
        store.save_changes(&next)?;
        cx.global_mut::<Self>().settings = next;
        Ok(())
    }

    /// Another window can save a new font size while this one still holds the old size.
    fn save_changes(&self, next: &Settings) -> anyhow::Result<()> {
        let folder = self.path.parent().context("settings: no settings folder")?;
        crate::stored::make(folder, "settings")?;
        // Lock a stable file because each save replaces settings.json.
        let path = self.path.with_extension("lock");
        let lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .with_context(|| format!("settings: cannot open {}", path.display()))?;
        lock.lock()
            .with_context(|| format!("settings: cannot lock {}", path.display()))?;
        let current = load(&self.path)?;
        if current == self.settings {
            return save(&self.path, next, "settings");
        }

        // Apply only the fields edited here, including fields omitted at their default.
        let before = serde_json::to_value(&self.settings)?;
        let after = serde_json::to_value(next)?;
        let mut merged = serde_json::to_value(&current)?;
        let fields = merged.as_object_mut().expect("settings are an object");
        for name in before.as_object().expect("settings are an object").keys() {
            if after.get(name).is_none() {
                fields.remove(name);
            }
        }
        for (name, value) in after.as_object().expect("settings are an object") {
            if before.get(name) != Some(value) {
                fields.insert(name.clone(), value.clone());
            }
        }
        let merged: Settings =
            serde_json::from_value(merged).context("settings: cannot merge changes")?;
        merged.validate().context("settings: conflicting changes")?;
        log::info!(
            "settings: merged changes with {}, font size {}",
            self.path.display(),
            merged.font_size
        );
        save(&self.path, &merged, "settings")
    }
}

/// Checks the terminal can load its family and each fallback; the error names the field.
fn fonts(settings: &Settings, cx: &App) -> anyhow::Result<()> {
    let fallbacks = settings
        .font_fallbacks
        .iter()
        .map(|family| ("font_fallbacks", family));
    let interface = (!settings.interface_font.is_empty())
        .then_some(("interface_font", &settings.interface_font));
    let cjk = (!settings.cjk_font.is_empty()).then_some(("cjk_font", &settings.cjk_font));
    let first = std::iter::once(("font_family", &settings.font_family));
    for (field, family) in first.chain(fallbacks).chain(cjk).chain(interface) {
        crate::term::load_font(&gpui::font(family.clone()), cx.text_system())
            .with_context(|| field.to_string())?;
    }
    Ok(())
}

/// The file's settings; defaults when there is no file. A file that fails to read or check is an error.
pub fn load(path: &Path) -> anyhow::Result<Settings> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            log::info!("settings: no file at {}, defaults", path.display());
            return Ok(Settings::default());
        }
        Err(error) => {
            return Err(error).with_context(|| format!("settings: cannot read {}", path.display()));
        }
    };
    let mut reader = serde_json::Deserializer::from_str(&text);
    let mut settings: Settings =
        serde_path_to_error::deserialize(&mut reader).map_err(|error| {
            anyhow::anyhow!(
                "settings: {} does not parse at `{}`: {}",
                path.display(),
                error.path(),
                error.inner()
            )
        })?;
    reader
        .end()
        .with_context(|| format!("settings: {} does not parse", path.display()))?;
    for (name, field) in [
        ("check_updates", &mut settings.dropped_check_updates),
        ("drag_sessions", &mut settings.dropped_drag_sessions),
        ("session_menu", &mut settings.dropped_session_menu),
        ("files_menu", &mut settings.dropped_files_menu),
    ] {
        if field.take().is_some() {
            log::info!(
                "settings: {} holds {name}, which was removed",
                path.display()
            );
        }
    }
    settings
        .validate()
        .with_context(|| format!("settings: {} holds a bad value", path.display()))?;
    log::info!(
        "settings: loaded {}, font size {}",
        path.display(),
        settings.font_size
    );
    Ok(settings)
}

/// Writes `value` as JSON to a temp file beside `path`, then renames it over `path`; errors name `owner`.
pub fn save(path: &Path, value: &impl serde::Serialize, owner: &str) -> anyhow::Result<()> {
    let folder = path
        .parent()
        .with_context(|| format!("{owner}: {} has no folder", path.display()))?;
    crate::stored::make(folder, owner)?;
    let mut text =
        serde_json::to_string_pretty(value).with_context(|| format!("{owner}: cannot encode"))?;
    text.push('\n');
    let count = SAVES.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_extension(format!("json.{}-{count}.tmp", std::process::id()));
    let written = write_new(&temp, &text, owner).and_then(|()| {
        replace(&temp, path).with_context(|| {
            format!(
                "{owner}: cannot rename {} over {}",
                temp.display(),
                path.display()
            )
        })
    });
    if let Err(error) = written {
        if temp.exists()
            && let Err(left) = fs::remove_file(&temp)
        {
            log::error!("{owner}: {} stays behind: {left}", temp.display());
        }
        return Err(error);
    }
    #[cfg(unix)]
    fs::File::open(folder)
        .and_then(|dir| dir.sync_all())
        .with_context(|| format!("{owner}: cannot sync {}", folder.display()))?;
    log::info!("{owner}: saved {}", path.display());
    Ok(())
}

#[cfg(unix)]
use std::fs::rename as replace;

/// Flush the replacement as well as the contents of the temporary file.
#[cfg(windows)]
fn replace(temp: &Path, path: &Path) -> std::io::Result<()> {
    use crate::registry::wide;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    let from = wide(temp.as_os_str());
    let to = wide(path.as_os_str());
    let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Creates new `temp` and writes `text` to the disk.
fn write_new(temp: &Path, text: &str, owner: &str) -> anyhow::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .with_context(|| format!("{owner}: cannot create {}", temp.display()))?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .with_context(|| format!("{owner}: cannot write {}", temp.display()))
}

/// Saves made by this process, so each temp file has its own name.
static SAVES: AtomicU64 = AtomicU64::new(0);
