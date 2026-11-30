use std::fs;
use std::path::{Path, PathBuf};

use mikasa_core::errors::ErrorInfo;
use mikasa_core::operations::EngineId;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use super::{blocking, path_not_allowed};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub id: EngineId,
    pub label: String,
    pub available: bool,
}

#[tauri::command]
#[specta::specta]
pub fn engine_availability(state: State<'_, AppState>) -> Vec<EngineStatus> {
    EngineId::ALL
        .into_iter()
        .map(|id| EngineStatus {
            id,
            label: id.label().into(),
            available: state.engines.is_available(id),
        })
        .collect()
}

#[tauri::command]
#[specta::specta]
pub async fn open_path(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<(), ErrorInfo> {
    let path = allowed(&state, path).await?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(could_not_open)
}

#[tauri::command]
#[specta::specta]
pub async fn reveal_path(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<(), ErrorInfo> {
    let path = allowed(&state, path).await?;
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(could_not_open)
}

/// Only files the user added and the outputs of this session's jobs can be opened.
async fn allowed(state: &AppState, path: PathBuf) -> Result<PathBuf, ErrorInfo> {
    let session_paths = state.session_paths.clone();
    let outputs: Vec<PathBuf> = state
        .runner
        .list()
        .into_iter()
        .filter_map(|job| job.output)
        .flat_map(|output| output.files)
        .collect();
    blocking(move || {
        let is_output = || outputs.iter().any(|output| same_file(output, &path));
        if session_paths.is_selected(&path) || is_output() {
            Ok(path)
        } else {
            Err(path_not_allowed())
        }
    })
    .await
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

fn could_not_open(error: tauri_plugin_opener::Error) -> ErrorInfo {
    ErrorInfo {
        code: "openFailed".into(),
        message: "Mikasa could not open this item. Check that it still exists.".into(),
        details: Some(error.to_string()),
    }
}
