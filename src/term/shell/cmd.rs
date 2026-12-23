//! cmd's marks and folder, ConEmu's raw OSC 9;9, through `PROMPT`.

/// cmd's marked `PROMPT`; `own` when the session's shell.
pub(crate) fn prompt(user: Option<&str>, own: bool) -> String {
    let user = user.unwrap_or("$P$G");
    // Ours, inherited, is marked again for this place.
    let user = [true, false]
        .into_iter()
        .find_map(|own| user.strip_prefix(&opening(own)))
        .and_then(|inner| inner.strip_suffix(CLOSING))
        .unwrap_or(user);
    // Another's marks stay as they are.
    if user.contains("133;A") {
        return user.to_string();
    }
    format!("{}{user}{CLOSING}", opening(own))
}

/// What ends a marked prompt.
const CLOSING: &str = "$E]133;B$E\\";

/// What starts it; nested, a program's prompt, unnamed.
fn opening(own: bool) -> String {
    let aid = if own { ";aid=elyterminal" } else { "" };
    format!("$E]133;A{aid}$E\\$E]9;9;$P$E\\")
}
