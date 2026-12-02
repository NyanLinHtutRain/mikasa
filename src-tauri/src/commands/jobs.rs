use std::path::PathBuf;

use mikasa_core::detect::{FileInfo, inspect};
use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_core::jobs::{Job, JobId};
use mikasa_core::operations::OptionValues;
use tauri::State;

use super::{blocking, path_not_allowed};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub async fn start_job(
    state: State<'_, AppState>,
    operation_id: String,
    paths: Vec<PathBuf>,
    options: OptionValues,
    output_folder: Option<PathBuf>,
) -> Result<Vec<JobId>, ErrorInfo> {
    let session_paths = state.session_paths.clone();
    let checked_folder = output_folder.clone();
    let files: Vec<FileInfo> = blocking(move || {
        check_folder(checked_folder)?;
        if !paths.iter().all(|path| session_paths.is_selected(path)) {
            return Err(path_not_allowed());
        }
        Ok(paths.iter().map(|path| inspect(path)).collect())
    })
    .await?;
    let count = files.len();
    let ids = state
        .runner
        .start(
            &operation_id,
            files,
            options,
            state.settings(),
            output_folder,
        )
        .map_err(|error| ErrorInfo::from(&error))?;
    log::info!("Started {operation_id} on {count} file(s)");
    Ok(ids)
}

/// Refuses an output folder that does not exist.
pub(super) fn check_folder(folder: Option<PathBuf>) -> Result<(), ErrorInfo> {
    match folder.filter(|folder| !folder.is_dir()) {
        Some(folder) => Err(ErrorInfo::from(&OpError::FolderNotWritable { folder })),
        None => Ok(()),
    }
}

#[tauri::command]
#[specta::specta]
pub fn cancel_job(state: State<'_, AppState>, id: JobId) {
    state.runner.cancel(id);
}

#[tauri::command]
#[specta::specta]
pub fn list_jobs(state: State<'_, AppState>) -> Vec<Job> {
    state.runner.list()
}

#[tauri::command]
#[specta::specta]
pub fn answer_password(state: State<'_, AppState>, id: JobId, password: String) {
    state.runner.answer_password(id, password);
}

#[tauri::command]
#[specta::specta]
pub fn continue_job(state: State<'_, AppState>, id: JobId) {
    state.runner.confirm(id);
}
