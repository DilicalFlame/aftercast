//! Keys from Windows Raw Input. A remapper (PowerToys, AutoHotkey) swallows the physical
//! key in its low-level hook and injects another; a hook of ours would see both, raw input
//! only what survives, so a remapped Caps Lock arrives as the Ctrl it now is.

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use rdev::{EventType, Key};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, ToUnicodeEx,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK,
    RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    HWND_MESSAGE, MSG, RI_KEY_BREAK, RI_KEY_E0, WM_INPUT,
};

/// Calls `on_event` for every key press (with the text it types) and release. Blocks.
pub fn listen(mut on_event: impl FnMut(EventType, Option<String>)) -> Result<(), String> {
    let failed = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    // SAFETY: a message-only window and a message loop owned by this thread; every buffer
    // is passed with its size.
    unsafe {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        );
        if window.is_null() {
            return Err(failed("raw input window"));
        }
        // Usage 1/6 is a keyboard; INPUTSINK delivers it while other windows have focus.
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 6,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: window,
        };
        if RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            return Err(failed("raw input registration"));
        }
        let mut state = [0u8; 256];
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_INPUT {
                let mut input: RAWINPUT = zeroed();
                let mut size = size_of::<RAWINPUT>() as u32;
                let read = GetRawInputData(
                    msg.lParam as _,
                    RID_INPUT,
                    (&raw mut input).cast(),
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as u32,
                );
                if read != u32::MAX && input.header.dwType == RIM_TYPEKEYBOARD {
                    let kb = input.data.keyboard;
                    let flags = u32::from(kb.Flags);
                    let vk = sided(kb.VKey, kb.MakeCode, flags & RI_KEY_E0 != 0);
                    // 255 is the filler half of an escaped scan code, not a key.
                    if vk < 255 {
                        let down = flags & RI_KEY_BREAK == 0;
                        hold(&mut state, vk, down);
                        let key = key_from_vk(vk);
                        if down {
                            let text = typed(vk, kb.MakeCode, state);
                            on_event(EventType::KeyPress(key), text);
                        } else {
                            on_event(EventType::KeyRelease(key), None);
                        }
                    }
                }
            }
            // Also frees the raw input data.
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

/// Raw input reports plain Shift, Ctrl and Alt; this tells left from right.
fn sided(vk: u16, scan: u16, e0: bool) -> u16 {
    match vk {
        0x10 => 0xA0 + u16::from(scan == 0x36),
        0x11 => 0xA2 + u16::from(e0),
        0x12 => 0xA4 + u16::from(e0),
        _ => vk,
    }
}

/// Marks `vk` down or up, and for a modifier its side-less code too.
fn hold(state: &mut [u8; 256], vk: u16, down: bool) {
    state[usize::from(vk)] = if down { 0x80 } else { 0 };
    if let 0xA0..=0xA5 = vk {
        let left = usize::from(vk & !1);
        state[0x10 + usize::from((vk - 0xA0) / 2)] = state[left] | state[left + 1];
    }
}

/// The text a press types in the focused window's layout.
fn typed(vk: u16, scan: u16, mut state: [u8; 256]) -> Option<String> {
    // AltGr is Ctrl+Alt to the layout.
    if state[0xA5] != 0 {
        state[0x11] = 0x80;
    }
    // SAFETY: the thread input is detached again at once; buffers are sized as passed.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        // Caps Lock's toggle is only current while attached to the focused thread.
        let attached = AttachThreadInput(GetCurrentThreadId(), thread, 1) != 0;
        state[0x14] = (GetKeyState(0x14) & 1) as u8;
        if attached {
            AttachThreadInput(GetCurrentThreadId(), thread, 0);
        }
        let mut buf = [0u16; 8];
        // Flag 4 leaves the keyboard's dead key state alone.
        // ponytail: so an accent from a dead key is recorded as the plain letter; compose it
        // here if someone types on such a layout.
        let len = ToUnicodeEx(
            u32::from(vk),
            u32::from(scan),
            state.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as i32,
            4,
            GetKeyboardLayout(thread),
        );
        (len > 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Virtual key code to the `rdev` name that `keys.jsonl.zst` stores.
fn key_from_vk(vk: u16) -> Key {
    use Key::*;
    const LETTERS: [Key; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [Key; 10] = [Num0, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9];
    const PAD: [Key; 10] = [Kp0, Kp1, Kp2, Kp3, Kp4, Kp5, Kp6, Kp7, Kp8, Kp9];
    const FS: [Key; 12] = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    let i = usize::from(vk);
    match vk {
        0x41..=0x5A => LETTERS[i - 0x41],
        0x30..=0x39 => DIGITS[i - 0x30],
        0x60..=0x69 => PAD[i - 0x60],
        0x70..=0x7B => FS[i - 0x70],
        0x08 => Backspace,
        0x09 => Tab,
        0x0D => Return,
        0x13 => Pause,
        0x14 => CapsLock,
        0x1B => Escape,
        0x20 => Space,
        0x21 => PageUp,
        0x22 => PageDown,
        0x23 => End,
        0x24 => Home,
        0x25 => LeftArrow,
        0x26 => UpArrow,
        0x27 => RightArrow,
        0x28 => DownArrow,
        0x2C => PrintScreen,
        0x2D => Insert,
        0x2E => Delete,
        0x5B => MetaLeft,
        0x5C => MetaRight,
        0x6A => KpMultiply,
        0x6B => KpPlus,
        0x6D => KpMinus,
        0x6E => KpDelete,
        0x6F => KpDivide,
        0x90 => NumLock,
        0x91 => ScrollLock,
        0xA0 => ShiftLeft,
        0xA1 => ShiftRight,
        0xA2 => ControlLeft,
        0xA3 => ControlRight,
        0xA4 => Alt,
        0xA5 => AltGr,
        0xBA => SemiColon,
        0xBB => Equal,
        0xBC => Comma,
        0xBD => Minus,
        0xBE => Dot,
        0xBF => Slash,
        0xC0 => BackQuote,
        0xDB => LeftBracket,
        0xDC => BackSlash,
        0xDD => RightBracket,
        0xDE => Quote,
        0xE2 => IntlBackslash,
        _ => Unknown(vk.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_keep_their_side_until_both_are_up() {
        assert_eq!(key_from_vk(sided(0x11, 0x1D, false)), Key::ControlLeft);
        assert_eq!(key_from_vk(sided(0x11, 0x1D, true)), Key::ControlRight);
        assert_eq!(key_from_vk(sided(0x10, 0x36, false)), Key::ShiftRight);
        assert_eq!(key_from_vk(sided(0x12, 0x38, true)), Key::AltGr);
        let mut state = [0; 256];
        hold(&mut state, 0xA2, true);
        hold(&mut state, 0xA3, true);
        hold(&mut state, 0xA2, false);
        assert_eq!(state[0x11], 0x80);
        hold(&mut state, 0xA3, false);
        assert_eq!(state[0x11], 0);
    }
}
