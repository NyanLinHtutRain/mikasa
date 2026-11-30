use serde::{Deserialize, Serialize};
use specta::Type;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use self::linux::Native;
#[cfg(target_os = "macos")]
pub use self::macos::Native;
#[cfg(target_os = "windows")]
pub use self::windows::Native;

/// Whether Mikasa can send the paste keystroke to the focused app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PasteSupport {
    Ready,
    /// macOS without Accessibility permission.
    NeedsPermission,
    /// Linux on Wayland, or without a display Mikasa can reach.
    Unavailable,
}

pub trait Platform {
    /// Sends the system paste keystroke, releasing hotkey modifiers that are still held.
    fn paste(&self) -> Result<(), String>;
    fn can_paste(&self) -> PasteSupport;
    /// Shows the system prompt that grants the paste permission, where one exists.
    fn request_paste_permission(&self) {}
}
