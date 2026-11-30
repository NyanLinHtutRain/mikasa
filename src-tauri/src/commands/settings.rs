use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::settings::Settings;
use tauri::State;

use super::blocking;
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings().as_ref().clone()
}

#[tauri::command]
#[specta::specta]
pub async fn set_settings(state: State<'_, AppState>, settings: Settings) -> Result<(), ErrorInfo> {
    if !settings.is_valid() {
        return Err(ErrorInfo {
            code: "invalidSettings".into(),
            message: "A setting has a value Mikasa cannot use. Check the values and try again."
                .into(),
            details: None,
        });
    }
    let dir = state.settings_dir.clone();
    let saved = settings.clone();
    blocking(move || {
        saved
            .save(&dir)
            .map_err(|error| ErrorInfo::from(&OpError::Io(error)))
    })
    .await?;
    state.replace_settings(settings);
    Ok(())
}
