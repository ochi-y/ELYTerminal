//! win32-input-mode, which ConPTY asks for: a key goes as Windows' own record, as Windows Terminal sends it.

use gpui::{Keystroke, Modifiers};
use windows_sys::Win32::{
    System::Console::{
        CAPSLOCK_ON, ENHANCED_KEY, LEFT_ALT_PRESSED, LEFT_CTRL_PRESSED, NUMLOCK_ON,
        RIGHT_ALT_PRESSED, RIGHT_CTRL_PRESSED, SCROLLLOCK_ON, SHIFT_PRESSED,
    },
    UI::Input::KeyboardAndMouse::{
        GetKeyState, GetKeyboardState, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC, MapVirtualKeyW,
        ToUnicode, VK_APPS, VK_BACK, VK_BROWSER_BACK, VK_BROWSER_FORWARD, VK_CAPITAL, VK_CONTROL,
        VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT,
        VK_LMENU, VK_LSHIFT, VK_MENU, VK_NEXT, VK_NUMLOCK, VK_PRIOR, VK_RCONTROL, VK_RETURN,
        VK_RIGHT, VK_RMENU, VK_SCROLL, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VkKeyScanW,
    },
};

use super::keys::Action;

/// The mode ConPTY sets, `CSI ? 9001 h`.
pub const MODE: u32 = 9001;

/// `keystroke` as ConPTY's win32-input-mode record.
pub fn record(keystroke: &Keystroke, action: Action, asked: Option<Modifiers>) -> Option<Vec<u8>> {
    let (key, enhanced) = virtual_key(&keystroke.key)?;
    let scan = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC) };
    let mut state = [0u8; 256];
    let mut unit = [0u16; 2];
    // Flag 4 leaves the keyboard's dead key as it is.
    let typed = unsafe {
        if GetKeyboardState(state.as_mut_ptr()) == 0 {
            log::error!("windows: the keyboard state did not read");
            return None;
        }
        if let Some(asked) = asked {
            held(&mut state, asked);
        }
        ToUnicode(
            u32::from(key),
            scan,
            state.as_ptr(),
            unit.as_mut_ptr(),
            unit.len() as i32,
            4,
        )
    };
    let unit = if typed == 1 { unit[0] } else { 0 };
    let down = u8::from(action != Action::Release);
    let control = control(enhanced, asked);
    Some(format!("\x1b[{key};{scan};{unit};{down};{control};1_").into_bytes())
}

/// The key's own character, where gpui named `made`, what Shift made of it, and dropped Shift.
pub fn unshifted(made: &str) -> Option<char> {
    let mut chars = made.chars();
    let (Some(made), None) = (chars.next(), chars.next()) else {
        return None;
    };
    if unsafe { GetKeyState(i32::from(VK_SHIFT)) } >= 0 {
        return None;
    }
    let mut buffer = [0u16; 2];
    let &mut [unit] = made.encode_utf16(&mut buffer) else {
        return None;
    };
    // The high byte names the modifiers the character takes: here Shift alone.
    let scan = unsafe { VkKeyScanW(unit) } as u16;
    if scan == u16::MAX || scan >> 8 != 1 {
        return None;
    }
    let own = unsafe { MapVirtualKeyW(u32::from(scan & 0xFF), MAPVK_VK_TO_CHAR) } & 0xFFFF;
    char::from_u32(own)
        .map(|own| own.to_ascii_lowercase())
        .filter(|own| !own.is_control())
}

/// The virtual key gpui's `name` stands for, and whether it sits in the enhanced block.
pub fn virtual_key(name: &str) -> Option<(u16, bool)> {
    let named = match name {
        "enter" => (VK_RETURN, false),
        "tab" => (VK_TAB, false),
        "escape" => (VK_ESCAPE, false),
        "backspace" => (VK_BACK, false),
        "space" => (VK_SPACE, false),
        "menu" => (VK_APPS, true),
        "back" => (VK_BROWSER_BACK, true),
        "forward" => (VK_BROWSER_FORWARD, true),
        "left" => (VK_LEFT, true),
        "up" => (VK_UP, true),
        "right" => (VK_RIGHT, true),
        "down" => (VK_DOWN, true),
        "home" => (VK_HOME, true),
        "end" => (VK_END, true),
        "pageup" => (VK_PRIOR, true),
        "pagedown" => (VK_NEXT, true),
        "insert" => (VK_INSERT, true),
        "delete" => (VK_DELETE, true),
        name => {
            if let Some(number) = name
                .strip_prefix('f')
                .and_then(|number| number.parse::<u16>().ok())
                .filter(|number| (1..=24).contains(number))
            {
                return Some((VK_F1 + number - 1, false));
            }
            let mut chars = name.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                return None;
            };
            let mut buffer = [0u16; 2];
            let &mut [unit] = ch.encode_utf16(&mut buffer) else {
                return None;
            };
            let scan = unsafe { VkKeyScanW(unit) } as u16;
            return (scan != u16::MAX).then_some((scan & 0xFF, false));
        }
    };
    Some(named)
}

/// `state` with only `asked`'s modifiers down, locks kept.
fn held(state: &mut [u8; 256], asked: Modifiers) {
    for key in state.iter_mut() {
        *key &= 1;
    }
    let keys = [
        (asked.shift, [VK_SHIFT, VK_LSHIFT]),
        (asked.control, [VK_CONTROL, VK_LCONTROL]),
        (asked.alt, [VK_MENU, VK_LMENU]),
    ];
    for key in keys
        .into_iter()
        .filter(|(down, _)| *down)
        .flat_map(|(_, keys)| keys)
    {
        state[usize::from(key)] |= 0x80;
    }
}

/// Windows' control key state, from `asked` when given.
fn control(enhanced: bool, asked: Option<Modifiers>) -> u32 {
    let down = |key: u16| unsafe { GetKeyState(i32::from(key)) } < 0;
    let on = |key: u16| unsafe { GetKeyState(i32::from(key)) } & 1 != 0;
    let (shift, left_ctrl, right_ctrl, left_alt, right_alt) = match asked {
        Some(asked) => (asked.shift, asked.control, false, asked.alt, false),
        None => (
            down(VK_SHIFT),
            down(VK_LCONTROL),
            down(VK_RCONTROL),
            down(VK_LMENU),
            down(VK_RMENU),
        ),
    };
    [
        (shift, SHIFT_PRESSED),
        (left_ctrl, LEFT_CTRL_PRESSED),
        (right_ctrl, RIGHT_CTRL_PRESSED),
        (left_alt, LEFT_ALT_PRESSED),
        (right_alt, RIGHT_ALT_PRESSED),
        (on(VK_CAPITAL), CAPSLOCK_ON),
        (on(VK_NUMLOCK), NUMLOCK_ON),
        (on(VK_SCROLL), SCROLLLOCK_ON),
        (enhanced, ENHANCED_KEY),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .fold(0, |state, (_, flag)| state | flag)
}
