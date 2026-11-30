use mikasa_core::errors::ErrorInfo;
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Wry};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, ShortcutState};

use crate::commands::clean;

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new()
        .with_handler(|app, _, event| {
            if event.state == ShortcutState::Pressed {
                clean::clean_and_paste(app);
            }
        })
        .build()
}

/// Registers `next` as the Clean Paste hotkey; if that fails, `previous` is registered again.
pub fn replace(
    app: &AppHandle,
    previous: Option<&str>,
    next: Option<&str>,
) -> Result<(), ErrorInfo> {
    let shortcuts = app.global_shortcut();
    if let Err(error) = shortcuts.unregister_all() {
        log::warn!("could not remove the Clean Paste hotkey: {error}");
    }
    let Some(next) = next else {
        return Ok(());
    };
    shortcuts.register(next).map_err(|error| {
        if let Some(previous) = previous
            && let Err(error) = shortcuts.register(previous)
        {
            log::warn!("could not restore the Clean Paste hotkey {previous}: {error}");
        }
        ErrorInfo {
            code: "hotkeyUnavailable".into(),
            message: "Mikasa could not use this hotkey. Another app may already use it. Choose a different one.".into(),
            details: Some(error.to_string()),
        }
    })
}
