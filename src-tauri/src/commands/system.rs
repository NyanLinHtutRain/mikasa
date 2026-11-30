use std::collections::BTreeSet;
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
    pub install_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfo {
    pub version: String,
    pub repository: String,
    pub notices: String,
}

const THIRD_PARTY_NOTICES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/resources/THIRD_PARTY.md"
));

#[tauri::command]
#[specta::specta]
pub fn about_info(app: AppHandle) -> AboutInfo {
    AboutInfo {
        version: app.package_info().version.to_string(),
        repository: env!("CARGO_PKG_REPOSITORY").into(),
        notices: THIRD_PARTY_NOTICES.into(),
    }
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
            install_url: id.install_url().map(String::from),
        })
        .collect()
}

/// Installed font family names, sorted. The system scan runs once per session.
#[tauri::command]
#[specta::specta]
pub async fn list_fonts(state: State<'_, AppState>) -> Result<Vec<String>, ErrorInfo> {
    if let Some(fonts) = state.fonts.get() {
        return Ok(fonts.clone());
    }
    let fonts = blocking(|| Ok(system_font_families())).await?;
    Ok(state.fonts.get_or_init(|| fonts).clone())
}

fn system_font_families() -> Vec<String> {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    database
        .faces()
        .filter_map(|face| face.families.first())
        .map(|(family, _)| family)
        // Names starting with a dot are private system fonts (macOS) that apps cannot select.
        .filter(|family| !family.starts_with('.'))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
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
