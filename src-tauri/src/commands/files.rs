use std::path::PathBuf;

use mikasa_core::catalog::{Category, CategoryInfo};
use mikasa_core::detect::{FileInfo, inspect};
use mikasa_core::errors::ErrorInfo;
use mikasa_core::operations::{ListedOperation, Platform};
use tauri::State;

use super::blocking;
use crate::state::AppState;

/// Identifies the files the user added and remembers them as selected.
#[tauri::command]
#[specta::specta]
pub async fn inspect_files(
    state: State<'_, AppState>,
    paths: Vec<PathBuf>,
) -> Result<Vec<FileInfo>, ErrorInfo> {
    let session_paths = state.session_paths.clone();
    blocking(move || {
        Ok(paths
            .iter()
            .map(|path| {
                session_paths.select(path);
                inspect(path)
            })
            .collect())
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub fn list_operations(state: State<'_, AppState>, files: Vec<FileInfo>) -> Vec<ListedOperation> {
    let settings = state.settings();
    let mut listed = state
        .registry
        .for_files(&files, Platform::current(), &state.engines);
    for operation in &mut listed {
        settings.apply_option_defaults(&mut operation.descriptor.options);
    }
    listed
}

#[tauri::command]
#[specta::specta]
pub fn list_families() -> Vec<CategoryInfo> {
    Category::ALL.into_iter().map(Category::info).collect()
}

/// Returns the files passed on the command line at launch, once.
#[tauri::command]
#[specta::specta]
pub fn take_startup_files(state: State<'_, AppState>) -> Vec<PathBuf> {
    state.take_startup_files()
}
