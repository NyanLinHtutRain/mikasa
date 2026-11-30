use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};

use super::{PasteSupport, Platform};

const HOTKEY_MODIFIERS: [VIRTUAL_KEY; 4] = [VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN];

pub struct Native;

impl Platform for Native {
    fn paste(&self) -> Result<(), String> {
        let mut inputs: Vec<INPUT> = HOTKEY_MODIFIERS
            .into_iter()
            .filter(|&key| is_down(key))
            .map(|key| keyboard(key, true))
            .collect();
        inputs.extend([
            keyboard(VK_CONTROL, false),
            keyboard(VK_V, false),
            keyboard(VK_V, true),
            keyboard(VK_CONTROL, true),
        ]);
        let size = i32::try_from(size_of::<INPUT>()).map_err(|error| error.to_string())?;
        // SAFETY: every INPUT is a fully initialized keyboard event and `size` is its size.
        let sent = unsafe { SendInput(&inputs, size) };
        if sent as usize == inputs.len() {
            Ok(())
        } else {
            Err(format!(
                "Windows sent {sent} of {} key events",
                inputs.len()
            ))
        }
    }

    fn can_paste(&self) -> PasteSupport {
        PasteSupport::Ready
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: GetAsyncKeyState only reads the current key state.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

fn keyboard(key: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
