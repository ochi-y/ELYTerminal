//! Text a one-line field shows holds no line break, since Ely's field turns one into a space.

use serde_json::Value;

use super::Settings;

/// `value` without `\n` or `\r`; the error names `field`.
pub fn one_line(field: &str, value: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !value.contains(['\n', '\r']),
        "{field} is {value:?}, with a line break, which a one-line field cannot show"
    );
    Ok(())
}

/// `value` with each line break a space, as Ely's one-line field shows it.
pub fn flat(value: &str) -> String {
    value.replace(['\n', '\r'], " ")
}

/// Text the settings window shows in a field of several lines: a snippet's text, and off Windows a profile's command line.
#[cfg(not(windows))]
const LINES: &[(&str, &str)] = &[("profiles", "command"), ("snippets", "text")];
/// On Windows `CommandLineToArgvW` keeps a line break inside a word, so a command line takes one line.
#[cfg(windows)]
const LINES: &[(&str, &str)] = &[("snippets", "text")];

/// The rows a profile's command line field takes.
pub const COMMAND_ROWS: usize = if cfg!(windows) { 1 } else { 4 };

/// Every text value the settings hold but `LINES`, each named by its path in the file.
pub fn check(settings: &Settings) -> anyhow::Result<()> {
    let mut value = serde_json::to_value(settings).expect("the settings serialize");
    for &(list, field) in LINES {
        let items = value[list].as_array_mut().expect("a list");
        items.iter_mut().for_each(|item| item[field] = Value::Null);
    }
    walk("", &value)
}

/// `key` under `path`, as the file nests it.
fn child(path: &str, key: &str) -> String {
    match path {
        "" => key.escape_debug().to_string(),
        _ => format!("{path}.{}", key.escape_debug()),
    }
}

/// Each string under `value`, keys too, at `path`.
fn walk(path: &str, value: &Value) -> anyhow::Result<()> {
    match value {
        Value::String(text) => one_line(path, text),
        Value::Array(items) => (items.iter().enumerate())
            .try_for_each(|(at, item)| walk(&format!("{path}[{at}]"), item)),
        Value::Object(fields) => fields.iter().try_for_each(|(key, field)| {
            let path = child(path, key);
            one_line(&format!("{path}'s key"), key)?;
            walk(&path, field)
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
    }
}
