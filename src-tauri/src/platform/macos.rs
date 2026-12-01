use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventTapLocation, CGPreflightPostEventAccess, CGRequestPostEventAccess,
};
use std::path::Path;
use std::process::Command;

use super::{PasteSupport, Platform};

const V_KEY: u16 = 9;

pub struct Native;

impl Platform for Native {
    fn paste(&self) -> Result<(), String> {
        for key_down in [true, false] {
            let event = CGEvent::new_keyboard_event(None, V_KEY, key_down)
                .ok_or("macOS could not create the paste keystroke")?;
            // Setting the flags drops the Shift the user may still hold from the hotkey.
            CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        }
        Ok(())
    }

    fn can_paste(&self) -> PasteSupport {
        if CGPreflightPostEventAccess() {
            PasteSupport::Ready
        } else {
            PasteSupport::NeedsPermission
        }
    }

    fn request_paste_permission(&self) {
        CGRequestPostEventAccess();
    }
    fn open_terminal(&self, dir: &Path) -> Result<(), String> {
        let output = Command::new("open")
            .args(["-a", "Terminal"])
            .arg(dir)
            .output()
            .map_err(|error| error.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().into())
        }
    }
}
