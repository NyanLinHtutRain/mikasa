use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "macos"))]
use std::process::Child;
use tauri::WebviewWindow;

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
    /// Opens the default terminal app in `dir`.
    fn open_terminal(&self, dir: &Path) -> Result<(), String>;
    /// Opens the system share sheet for the items: AirDrop on macOS, Share on Windows.
    fn share(&self, _window: &WebviewWindow, _paths: &[PathBuf]) -> Result<(), String> {
        Err("this system has no share sheet".into())
    }
}

/// Runs `task` on the app's main thread, where the system share sheets must open, and waits for it.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn on_main_thread<T: Send + 'static>(
    window: &WebviewWindow,
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    window
        .run_on_main_thread(move || {
            let _ = sender.send(task());
        })
        .map_err(|error| error.to_string())?;
    receiver.recv().map_err(|error| error.to_string())?
}

/// Waits for a launched app in the background so it leaves no zombie process behind.
#[cfg(not(target_os = "macos"))]
fn reap(mut child: Child) {
    std::thread::spawn(move || child.wait());
}
