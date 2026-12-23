//! The folder and the program the command line names for the first session.

use std::{ffi::OsString, path::PathBuf};

use anyhow::Context as _;

const USAGE: &str = "usage: elyterminal [FOLDER | --working-directory FOLDER | --working-directory=FOLDER | --startingDirectory FOLDER | --startingDirectory=FOLDER | -d FOLDER] [-T TITLE] [--noclose] [-e PROGRAM [ARG...]]";

/// xdg-terminal-exec's, Windows Terminal's and the short form.
const FOLDER_OPTIONS: [&str; 3] = ["--working-directory", "--startingDirectory", "-d"];

/// What the command line asks of the first session.
#[derive(Debug, PartialEq)]
pub struct Args {
    /// Bare or after a folder option.
    pub folder: Option<PathBuf>,
    /// Everything after `-e`, as written.
    pub command: Option<(String, Vec<String>)>,
    /// `-T`'s, the first session's name, as `x-terminal-emulator` passes a title.
    pub title: Option<String>,
    /// `--noclose`, as KIO passes Konsole's: the program's pane stays after it ends.
    pub hold: bool,
}

/// Whether COM started this copy, `-Embedding` alone, to take a console session Windows hands over.
#[cfg(windows)]
pub fn embedded(args: impl Iterator<Item = OsString>) -> bool {
    let args: Vec<_> = args.collect();
    args.len() == 1 && args[0].eq_ignore_ascii_case("-Embedding")
}

/// Reads `args`: a folder, bare or after an option, `-T`, `--noclose`, then `-e` and a program with its arguments.
pub fn parse(mut args: impl Iterator<Item = OsString>) -> anyhow::Result<Args> {
    let mut folder = None;
    let mut command = None;
    let mut title = None;
    let mut hold = false;
    while let Some(arg) = args.next() {
        if arg == "-T" {
            anyhow::ensure!(title.is_none(), "app: more than one -T; {USAGE}");
            let named = args
                .next()
                .with_context(|| format!("app: -T has no title; {USAGE}"))?;
            let named = named.into_string().map_err(|named| {
                anyhow::anyhow!("app: -T's {} is not UTF-8", named.to_string_lossy())
            })?;
            crate::settings::one_line("-T's title", &named)
                .map_err(|why| anyhow::anyhow!("app: {why}; {USAGE}"))?;
            // Trimmed as a rename trims a session's name; a blank one names nothing.
            let named = named.trim().to_string();
            anyhow::ensure!(!named.is_empty(), "app: -T's title is blank; {USAGE}");
            log::info!("app: the first session is named {named:?}, as asked");
            title = Some(named);
            continue;
        }
        if arg == "--noclose" {
            log::info!("app: --noclose, so the program's pane stays after it ends");
            hold = true;
            continue;
        }
        if arg == "-e" {
            let words = args
                .by_ref()
                .map(|word| {
                    word.into_string().map_err(|word| {
                        anyhow::anyhow!("app: -e's {} is not UTF-8", word.to_string_lossy())
                    })
                })
                .collect::<anyhow::Result<Vec<_>>>()?;
            let (program, rest) = words
                .split_first()
                .with_context(|| format!("app: -e names no program; {USAGE}"))?;
            log::info!("app: the first session runs {program} {rest:?}, as asked");
            command = Some((program.clone(), rest.to_vec()));
            break;
        }
        anyhow::ensure!(folder.is_none(), "app: more than one folder; {USAGE}");
        let arg = if let Some(value) = joined(&arg) {
            anyhow::ensure!(
                !value.is_empty(),
                "app: the folder option has no value; {USAGE}"
            );
            value
        } else if FOLDER_OPTIONS.iter().any(|option| arg == *option) {
            args.next()
                .with_context(|| format!("app: the folder option has no value; {USAGE}"))?
        } else {
            arg
        };
        folder = Some(named(arg)?);
    }
    Ok(Args {
        folder,
        command,
        title,
        hold,
    })
}

/// The folder of a long option and its value in one word, `--working-directory=FOLDER`, as a desktop's Open in Terminal passes it.
fn joined(arg: &OsString) -> Option<OsString> {
    let bytes = arg.as_encoded_bytes();
    FOLDER_OPTIONS
        .iter()
        .filter(|option| option.starts_with("--"))
        .find_map(|option| bytes.strip_prefix(option.as_bytes())?.strip_prefix(b"="))
        // SAFETY: split right after the ASCII `=`, so the rest is still a valid encoding.
        .map(|rest| unsafe { OsString::from_encoded_bytes_unchecked(rest.to_vec()) })
}

/// The folder `arg` names, as a full path.
fn named(arg: OsString) -> anyhow::Result<PathBuf> {
    let path = std::path::absolute(unquoted(arg, cfg!(windows)))
        .context("app: the folder argument makes no full path")?;
    anyhow::ensure!(
        path.is_dir(),
        "app: {} names no folder; {USAGE}",
        path.display()
    );
    log::info!(
        "app: the first session starts in {}, as asked",
        path.display()
    );
    Ok(path)
}

/// Explorer's `"C:\"` arrives as `C:"`; no name holds a quote.
fn unquoted(arg: OsString, windows: bool) -> PathBuf {
    match arg.to_str().and_then(|text| text.strip_suffix('"')) {
        Some(stem) if windows => format!("{stem}\\").into(),
        _ => arg.into(),
    }
}
