//! Where ELYTerminal keeps what it stores: a `data` folder beside the executable when one lies there, else the platform's folders.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use std::io::ErrorKind;

use anyhow::{Context as _, bail};

/// The paths of what the app stores.
#[derive(Debug, PartialEq)]
pub struct Stored {
    /// The `data` folder beside the executable, when it holds everything below.
    pub data: Option<PathBuf>,
    pub settings: PathBuf,
    pub sessions: PathBuf,
    pub shell_integration: PathBuf,
}

static STORED: OnceLock<Stored> = OnceLock::new();

/// The paths for this executable, taken once for the process.
pub fn stored() -> anyhow::Result<&'static Stored> {
    if let Some(stored) = STORED.get() {
        return Ok(stored);
    }
    let exe = std::env::current_exe().context("stored: this executable's path does not read")?;
    let stored = beside(&exe)?;
    Ok(STORED.get_or_init(|| stored))
}

/// Creates `folder` for `owner`; inside a `data` folder one level at a time below it, so a `data` folder that is gone is never made again.
pub fn make(folder: &Path, owner: &str) -> anyhow::Result<()> {
    made(stored()?.data.as_deref(), folder, owner)
}

fn made(data: Option<&Path>, folder: &Path, owner: &str) -> anyhow::Result<()> {
    let Some((data, inside)) = data.and_then(|data| Some((data, folder.strip_prefix(data).ok()?)))
    else {
        return std::fs::create_dir_all(folder)
            .with_context(|| format!("{owner}: cannot create {}", folder.display()));
    };
    let gone = || {
        format!(
            "{owner}: the data folder {} is gone and is not made again",
            data.display()
        )
    };
    let mut at = data.to_path_buf();
    let Some(_) = inside.components().next() else {
        return match std::fs::metadata(data) {
            Ok(found) if found.is_dir() => Ok(()),
            Ok(_) => bail!(
                "{owner}: the data folder {} is not a folder",
                data.display()
            ),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(anyhow::Error::msg(gone())),
            Err(error) => {
                Err(error).with_context(|| format!("{owner}: {} does not read", data.display()))
            }
        };
    };
    for part in inside.components() {
        at.push(part);
        match std::fs::create_dir(&at) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists && at.is_dir() => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(error).with_context(gone);
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("{owner}: cannot create {}", at.display()));
            }
        }
    }
    Ok(())
}

/// `data` beside `exe`'s real file, or beside its `.app` bundle, when it is a folder; else the platform's config and data folders.
fn beside(exe: &Path) -> anyhow::Result<Stored> {
    let real = dunce::canonicalize(exe)
        .with_context(|| format!("stored: {} does not resolve", exe.display()))?;
    let mut folder = real
        .parent()
        .with_context(|| format!("stored: {} lies in no folder", real.display()))?;
    if folder.ends_with(Path::new("Contents").join("MacOS"))
        && let Some(bundle) = folder.parent().and_then(Path::parent)
        && bundle
            .extension()
            .is_some_and(|extension| extension == "app")
    {
        folder = bundle
            .parent()
            .with_context(|| format!("stored: {} lies in no folder", bundle.display()))?;
    }
    let data = folder.join("data");
    let folder = match std::fs::metadata(&data) {
        Ok(found) => found.is_dir(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            return Err(error).with_context(|| format!("stored: {} does not read", data.display()));
        }
    };
    if folder {
        return Ok(Stored {
            settings: data.join("settings.json"),
            sessions: data.join("sessions.json"),
            shell_integration: data.join("shell-integration"),
            data: Some(data),
        });
    }
    let config = dirs::config_dir()
        .context("stored: the platform names no config folder")?
        .join("ELYTerminal");
    let shell_integration = dirs::data_local_dir()
        .context("stored: the platform names no data folder")?
        .join("ELYTerminal")
        .join("shell-integration");
    Ok(Stored {
        data: None,
        settings: config.join("settings.json"),
        sessions: config.join("sessions.json"),
        shell_integration,
    })
}
