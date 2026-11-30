use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::settings::Settings;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;

use super::blocking;
use crate::hotkey;
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings().as_ref().clone()
}

#[tauri::command]
#[specta::specta]
pub async fn set_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<(), ErrorInfo> {
    if !settings.is_valid() {
        return Err(ErrorInfo {
            code: "invalidSettings".into(),
            message: "A setting has a value Mikasa cannot use. Check the values and try again."
                .into(),
            details: None,
        });
    }
    let dir = state.settings_dir.clone();
    let previous_hotkey = state.settings().clean_hotkey.clone();
    let saved = settings.clone();
    blocking(move || {
        if previous_hotkey != saved.clean_hotkey {
            hotkey::replace(
                &app,
                previous_hotkey.as_deref(),
                saved.clean_hotkey.as_deref(),
            )?;
        }
        apply_launch_at_login(&app, saved.launch_at_login).map_err(|error| ErrorInfo {
            code: "launchAtLoginFailed".into(),
            message: "Mikasa could not change launch at login. Check your system's login items and try again.".into(),
            details: Some(error.to_string()),
        })?;
        saved
            .save(&dir)
            .map_err(|error| ErrorInfo::from(&OpError::Io(error)))
    })
    .await?;
    state.runner.set_concurrency(settings.job_concurrency());
    state.replace_settings(settings);
    Ok(())
}

/// Registers or removes the login item so the system matches the setting.
pub fn apply_launch_at_login(
    app: &AppHandle,
    enabled: bool,
) -> Result<(), tauri_plugin_autostart::Error> {
    let autolaunch = app.autolaunch();
    if autolaunch.is_enabled()? == enabled {
        return Ok(());
    }
    if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    }
}
