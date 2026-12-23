/// A button as reports name it; the wheel's two turns count as buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

/// What the mouse did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Press,
    Release,
    Motion,
}

/// A mouse event a program may ask for.
#[derive(Clone, Copy, Debug)]
pub struct Report {
    /// None for motion with no button down.
    pub button: Option<Button>,
    pub gesture: Gesture,
    /// Column and row on screen, from 0.
    pub cell: (usize, usize),
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// The mouse events a program asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tracking {
    #[default]
    Off,
    /// Mode 9: presses alone, no modifiers.
    X10,
    /// Mode 1000: presses and releases.
    Normal,
    /// Mode 1002: and motion with a button down.
    Button,
    /// Mode 1003: and all motion.
    Any,
}

/// The bytes reports go in: xterm's default, mode 1005 or mode 1006.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    X10,
    Utf8,
    Sgr,
}

/// How a program asked for the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MouseMode {
    pub tracking: Tracking,
    pub format: Format,
}

impl MouseMode {
    /// Follows `CSI ? mode h` or `l`; as in xterm, a reset ends the tracking or format.
    pub fn apply(&mut self, mode: u32, set: bool) {
        let tracking = match mode {
            9 => Tracking::X10,
            1000 => Tracking::Normal,
            1002 => Tracking::Button,
            1003 => Tracking::Any,
            1005 | 1006 => {
                self.format = match (set, mode) {
                    (false, _) => Format::X10,
                    (true, 1005) => Format::Utf8,
                    (true, _) => Format::Sgr,
                };
                return;
            }
            _ => return,
        };
        self.tracking = if set { tracking } else { Tracking::Off };
    }
}

/// The bytes `report` sends; none when unasked for or past what the format holds.
pub fn encode(report: &Report, mode: MouseMode) -> Option<Vec<u8>> {
    let clicked = matches!(
        report.button,
        Some(Button::Left | Button::Middle | Button::Right)
    );
    let wanted = match mode.tracking {
        Tracking::Off => false,
        Tracking::X10 => report.gesture == Gesture::Press && clicked,
        Tracking::Normal => report.gesture != Gesture::Motion,
        Tracking::Button => report.gesture != Gesture::Motion || report.button.is_some(),
        Tracking::Any => true,
    };
    if !wanted {
        return None;
    }
    let sgr = mode.format == Format::Sgr;
    let mut code = match report.button {
        None => 3,
        Some(_) if report.gesture == Gesture::Release && !sgr => 3,
        Some(Button::Left) => 0,
        Some(Button::Middle) => 1,
        Some(Button::Right) => 2,
        Some(Button::WheelUp) => 64,
        Some(Button::WheelDown) => 65,
    };
    if mode.tracking != Tracking::X10 {
        code +=
            4 * u32::from(report.shift) + 8 * u32::from(report.alt) + 16 * u32::from(report.ctrl);
    }
    if report.gesture == Gesture::Motion {
        code += 32;
    }
    let (column, row) = (report.cell.0 + 1, report.cell.1 + 1);
    if sgr {
        let end = if report.gesture == Gesture::Release {
            'm'
        } else {
            'M'
        };
        return Some(format!("\x1b[<{code};{column};{row}{end}").into_bytes());
    }
    let utf8 = mode.format == Format::Utf8;
    let most = if utf8 { 0x7FF - 32 } else { 0xFF - 32 };
    if column > most || row > most {
        log::debug!("mouse: cell {column},{row} is past what the format holds");
        return None;
    }
    let mut bytes = b"\x1b[M".to_vec();
    bytes.push(32 + code as u8);
    for value in [column, row] {
        let value = 32 + value as u32;
        if utf8 {
            let ch = char::from_u32(value).expect("a code point under U+0800");
            bytes.extend(ch.to_string().as_bytes());
        } else {
            bytes.push(value as u8);
        }
    }
    Some(bytes)
}
