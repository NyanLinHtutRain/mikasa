use tauri::{AppHandle, Manager, RunEvent, Window, WindowEvent};

use crate::commands::float;

const MAIN: &str = "main";

pub fn show_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    let shown = window
        .show()
        .and_then(|()| window.unminimize())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        log::warn!("Could not show the main window: {error}");
    }
}

/// Closing the main window hides it so Mikasa keeps running in the tray.
/// A closed Float window forgets its item.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::Destroyed = event {
        float::forget(window);
    }
    if window.label() == MAIN
        && let WindowEvent::CloseRequested { api, .. } = event
    {
        api.prevent_close();
        if let Err(error) = window.hide() {
            log::warn!("Could not hide the main window: {error}");
        }
    }
}

/// A Dock click on macOS shows the hidden window again.
#[cfg(target_os = "macos")]
pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    if let RunEvent::Reopen { .. } = event {
        show_main(app);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn on_run_event(_app: &AppHandle, _event: RunEvent) {}
