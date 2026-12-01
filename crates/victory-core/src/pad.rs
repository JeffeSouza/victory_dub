//! The keyboard's stand-in gamepad: which key drives each gamepad control.
//!
//! Input reads the keys through it, and anything that shows a control to
//! the player names the key from it, so both agree. It knows nothing of
//! readings or devices.

/// The Windows virtual key of Backspace.
pub const VK_BACK: u8 = 0x08;
/// The Windows virtual key of Tab.
pub const VK_TAB: u8 = 0x09;
/// The Windows virtual key of Enter.
pub const VK_RETURN: u8 = 0x0D;
/// The Windows virtual key of Esc.
pub const VK_ESCAPE: u8 = 0x1B;
/// The Windows virtual key of the left arrow.
pub const VK_LEFT: u8 = 0x25;
/// The Windows virtual key of the up arrow.
pub const VK_UP: u8 = 0x26;
/// The Windows virtual key of the right arrow.
pub const VK_RIGHT: u8 = 0x27;
/// The Windows virtual key of the down arrow.
pub const VK_DOWN: u8 = 0x28;

/// Declares the gamepad's controls and the list of all of them from one
/// list, so that the list cannot miss a control.
macro_rules! pad_controls {
    ($($control:ident),* $(,)?) => {
        /// A control of a gamepad.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum PadControl {
            $($control),*
        }

        impl PadControl {
            /// Every control, in the order declared.
            pub const ALL: &[Self] = &[$(Self::$control),*];
        }
    };
}

pad_controls!(
    Menu,
    View,
    A,
    B,
    X,
    Y,
    Up,
    Down,
    Left,
    Right,
    LeftShoulder,
    RightShoulder,
    LeftStick,
    RightStick,
    LeftTrigger,
    RightTrigger,
    LeftStickUp,
    LeftStickDown,
    LeftStickLeft,
    LeftStickRight,
    RightStickUp,
    RightStickDown,
    RightStickLeft,
    RightStickRight,
);

/// The virtual key that drives `control` on the keyboard's stand-in gamepad;
/// README lists them.
#[must_use]
pub const fn fallback_key(control: PadControl) -> u8 {
    match control {
        PadControl::Menu => VK_ESCAPE,
        PadControl::View => VK_TAB,
        PadControl::A => VK_RETURN,
        PadControl::B => VK_BACK,
        PadControl::X => b'X',
        PadControl::Y => b'Y',
        PadControl::Up => VK_UP,
        PadControl::Down => VK_DOWN,
        PadControl::Left => VK_LEFT,
        PadControl::Right => VK_RIGHT,
        PadControl::LeftShoulder => b'Q',
        PadControl::RightShoulder => b'E',
        PadControl::LeftStick => b'F',
        PadControl::RightStick => b'H',
        PadControl::LeftTrigger => b'Z',
        PadControl::RightTrigger => b'C',
        PadControl::LeftStickUp => b'W',
        PadControl::LeftStickDown => b'S',
        PadControl::LeftStickLeft => b'A',
        PadControl::LeftStickRight => b'D',
        PadControl::RightStickUp => b'I',
        PadControl::RightStickDown => b'K',
        PadControl::RightStickLeft => b'J',
        PadControl::RightStickRight => b'L',
    }
}

/// The Windows virtual key of the left mouse button.
pub const VK_LBUTTON: u8 = 0x01;
/// The Windows virtual key of the right mouse button.
pub const VK_RBUTTON: u8 = 0x02;
/// The Windows virtual key of the space bar.
pub const VK_SPACE: u8 = 0x20;
/// The Windows virtual key of Left Shift.
pub const VK_LSHIFT: u8 = 0xA0;
/// The Windows virtual key of the left Ctrl.
pub const VK_LCONTROL: u8 = 0xA2;

/// The key (or mouse button) that drives `control` in VIctory-AMD's PC
/// keyboard + mouse layout (`VICTORY_KBM_PC=1`, `gameinput.rs` `PC_BUTTONS`).
#[must_use]
pub const fn pc_kbm_key(control: PadControl) -> u8 {
    match control {
        PadControl::Menu => VK_ESCAPE,
        PadControl::View => b'V',
        PadControl::A => VK_LSHIFT,
        PadControl::B => b'R',
        PadControl::X => VK_SPACE,
        PadControl::Y => b'F',
        PadControl::Up => b'M',
        PadControl::Down => b'Z',
        PadControl::Left => b'G',
        PadControl::Right => b'E',
        PadControl::LeftShoulder => VK_TAB,
        PadControl::RightShoulder => b'Q',
        PadControl::LeftStick => VK_LCONTROL,
        PadControl::RightStick => b'C',
        PadControl::LeftTrigger => VK_RBUTTON,
        PadControl::RightTrigger => VK_LBUTTON,
        PadControl::LeftStickUp => b'W',
        PadControl::LeftStickDown => b'S',
        PadControl::LeftStickLeft => b'A',
        PadControl::LeftStickRight => b'D',
        PadControl::RightStickUp => b'I',
        PadControl::RightStickDown => b'K',
        PadControl::RightStickLeft => b'J',
        PadControl::RightStickRight => b'L',
    }
}

/// The key (or mouse button) that drives `control` in the GTA V PC-style
/// layout (`VICTORY_KBM_GTA=1`, `gameinput.rs` `GTA_BUTTONS`): the first key
/// of each control there, as a prompt shows it.
#[must_use]
pub const fn gta_key(control: PadControl) -> u8 {
    match control {
        PadControl::Menu => VK_ESCAPE,
        PadControl::View => b'V',
        PadControl::A => VK_RETURN,
        PadControl::B => VK_BACK,
        PadControl::X => VK_SPACE,
        PadControl::Y => b'F',
        PadControl::Up => VK_UP,
        PadControl::Down => VK_DOWN,
        PadControl::Left => VK_LEFT,
        PadControl::Right => b'E',
        PadControl::LeftShoulder => VK_TAB,
        PadControl::RightShoulder => b'Q',
        PadControl::LeftStick => VK_LCONTROL,
        PadControl::RightStick => b'C',
        PadControl::LeftTrigger => VK_RBUTTON,
        PadControl::RightTrigger => VK_LBUTTON,
        PadControl::LeftStickUp => b'W',
        PadControl::LeftStickDown => b'S',
        PadControl::LeftStickLeft => b'A',
        PadControl::LeftStickRight => b'D',
        PadControl::RightStickUp => b'I',
        PadControl::RightStickDown => b'K',
        PadControl::RightStickLeft => b'J',
        PadControl::RightStickRight => b'L',
    }
}

/// The key a prompt shows for `control`: `VICTORY_KBM_PC` takes priority
/// (matching VIctory-AMD's `PC_BUTTONS`), then `VICTORY_KBM_GTA`, else
/// [`fallback_key`].
#[must_use]
pub fn shown_key(control: PadControl) -> u8 {
    #[derive(Clone, Copy)]
    enum Layout {
        Fallback,
        PcKbm,
        Gta,
    }
    static LAYOUT: std::sync::OnceLock<Layout> = std::sync::OnceLock::new();
    let parse = |name: &str| {
        std::env::var(name).is_ok_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
    };
    let layout = *LAYOUT.get_or_init(|| {
        if parse("VICTORY_KBM_PC") {
            Layout::PcKbm
        } else if parse("VICTORY_KBM_GTA") {
            Layout::Gta
        } else {
            Layout::Fallback
        }
    });
    match layout {
        Layout::PcKbm => pc_kbm_key(control),
        Layout::Gta => gta_key(control),
        Layout::Fallback => fallback_key(control),
    }
}

#[cfg(test)]
mod tests {
    use super::{PadControl, fallback_key};

    #[test]
    fn every_control_has_a_key_of_its_own() {
        let mut keys: Vec<u8> = PadControl::ALL.iter().map(|&c| fallback_key(c)).collect();
        keys.sort_unstable();
        keys.dedup();

        assert_eq!(keys.len(), 24);
    }
}
