use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use mikasa_core::errors::{ErrorInfo, OpError};
use mikasa_engines::mupdf;
use tauri::{AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;

use super::path_not_allowed;
use crate::state::AppState;

const THUMBNAIL_SIZE: u32 = 256;

#[tauri::command]
#[specta::specta]
pub async fn pdf_page_count(state: State<'_, AppState>, path: PathBuf) -> Result<u32, ErrorInfo> {
    if !state.session_paths.is_selected(&path) {
        return Err(path_not_allowed());
    }
    let cancel = CancellationToken::new();
    mupdf::page_count(&state.sidecars, &path, &cancel)
        .await
        .map_err(|error| ErrorInfo::from(&error))
}

/// Renders a thumbnail of one PDF page into the cache folder; unchanged files reuse it.
#[tauri::command]
#[specta::specta]
pub async fn pdf_thumbnail(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    page: u32,
) -> Result<PathBuf, ErrorInfo> {
    if !state.session_paths.is_selected(&path) {
        return Err(path_not_allowed());
    }
    thumbnail(&app, &state, &path, page)
        .await
        .map_err(|error| ErrorInfo::from(&error))
}

async fn thumbnail(
    app: &AppHandle,
    state: &AppState,
    pdf: &Path,
    page: u32,
) -> Result<PathBuf, OpError> {
    let folder = app
        .path()
        .app_cache_dir()
        .map_err(|error| OpError::Io(std::io::Error::other(error)))?
        .join("previews");
    let thumbnail = folder.join(format!("pdf-{:016x}-{page}.png", file_key(pdf)?));
    if thumbnail.is_file() {
        return Ok(thumbnail);
    }
    fs::create_dir_all(&folder)?;
    let temp = tempfile::Builder::new()
        .suffix(".png")
        .tempfile_in(&folder)?
        .into_temp_path();
    let cancel = CancellationToken::new();
    mupdf::thumbnail(&state.sidecars, pdf, page, THUMBNAIL_SIZE, &temp, &cancel).await?;
    temp.persist(&thumbnail).map_err(|error| error.error)?;
    Ok(thumbnail)
}

/// Changes when the file at `path` is replaced or edited.
fn file_key(path: &Path) -> Result<u64, OpError> {
    let metadata = fs::metadata(path)?;
    let mut hasher = DefaultHasher::new();
    fs::canonicalize(path)?.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    metadata.modified()?.hash(&mut hasher);
    Ok(hasher.finish())
}
