/// A semantic prompt mark a program sends, OSC 133.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A prompt starts: A, or N, saying how its line takes a click.
    Prompt(Click),
    /// The prompt ends and input starts: B, or I.
    Input,
    /// Input ends and the command's output starts: C.
    Output,
    /// The command ended, with the status it gave: D.
    Done(Option<i32>),
}

/// How the line a prompt reads takes a click, as its start's `click_events` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Arrows the terminal counts.
    Arrows,
    /// A mouse press at the click's place on the screen, `click_events=1`.
    Absolute,
    /// A mouse press, its row counted from the prompt's first, `click_events=2`.
    Relative,
}

/// The mark in an OSC 133 body past `133;`; none for one the terminal takes no action on.
pub(crate) fn read(body: &[u8]) -> Option<Mark> {
    let shown = || String::from_utf8_lossy(body);
    let Some((&letter, rest)) = body.split_first() else {
        log::warn!("pty: OSC 133 without a mark");
        return None;
    };
    let options = match rest {
        [] => rest,
        [b';', options @ ..] => options,
        _ => {
            log::warn!("pty: OSC 133;{} is no mark", shown());
            return None;
        }
    };
    match letter {
        b'A' | b'N' => Some(Mark::Prompt(click(options))),
        b'B' | b'I' => Some(Mark::Input),
        b'C' => Some(Mark::Output),
        b'D' => Some(Mark::Done(status(options))),
        // L's fresh line needs the cursor, unseen before the parser; P adds nothing to A.
        b'L' | b'P' => {
            log::debug!("pty: OSC 133;{} takes no action here", shown());
            None
        }
        _ => {
            log::warn!("pty: OSC 133;{} is no mark", shown());
            None
        }
    }
}

/// Whether a mark of any letter names ELYTerminal's integration, `aid=elyterminal`.
pub(crate) fn ours(body: &[u8]) -> bool {
    body.split(|&byte| byte == b';')
        .skip(1)
        .any(|option| option == b"aid=elyterminal")
}

/// The session's token its shell's marks carry, `ely=TOKEN`.
pub(crate) fn token(body: &[u8]) -> Option<&[u8]> {
    body.split(|&byte| byte == b';')
        .skip(1)
        .find_map(|option| option.strip_prefix(b"ely="))
}

/// Whether an A or N body names our integration, `aid=elyterminal`.
pub(crate) fn named(body: &[u8]) -> bool {
    matches!(body.first(), Some(b'A' | b'N')) && ours(body)
}

/// How A's options say its line takes a click; arrows without `click_events`.
fn click(options: &[u8]) -> Click {
    let value = options
        .split(|&byte| byte == b';')
        .find_map(|option| option.strip_prefix(b"click_events="));
    match value {
        None | Some(b"0") => Click::Arrows,
        Some(b"1") => Click::Absolute,
        Some(b"2") => Click::Relative,
        Some(other) => {
            log::warn!(
                "pty: OSC 133;A with click_events={}, no such mode, so arrows",
                String::from_utf8_lossy(other)
            );
            Click::Arrows
        }
    }
}

/// D's status, its first option; none when the program gave none or no number.
fn status(options: &[u8]) -> Option<i32> {
    let first = options.split(|&byte| byte == b';').next()?;
    if first.is_empty() {
        return None;
    }
    let status = std::str::from_utf8(first)
        .ok()
        .and_then(|text| text.parse().ok());
    if status.is_none() {
        log::warn!(
            "pty: OSC 133;D with a status that is no number ({})",
            String::from_utf8_lossy(first)
        );
    }
    status
}
